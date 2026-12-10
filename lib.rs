//! # LastCall — a zero-fee, real-time auction house on a MagicBlock Ephemeral Rollup.
//!
//! Entertainment collectibles (opening-night reels, signed stubs, premiere stills) are listed on
//! Solana, delegated into an Ephemeral Rollup, and bid on with 10 ms finality. Every bid inside the
//! closing window pushes the deadline forward ("last call"), so a snipe never ends an auction — the
//! clock only stops when nobody answers. The winning bid settles inside the rollup and the lot is
//! committed and undelegated back to Solana, so the winner owns it on the base layer.
//!
//! Money moves only between accounts the rollup can already write: every bidder keeps a `Stake`
//! PDA that is delegated alongside the lot, so a bid is a transfer between two delegated accounts
//! instead of a wallet write the rollup would have to reject. Cash leaves to a wallet on the base
//! layer, after undelegation. There is no platform fee and no bid fee.
//!
//! This crate depends on nothing but `solana-program`: the delegation and commit CPIs are built
//! from the wire format the MagicBlock programs document, so the whole protocol is auditable in
//! one file.

use solana_program::{
    account_info::{next_account_info, AccountInfo},
    clock::Clock,
    entrypoint::ProgramResult,
    msg,
    program::{invoke, invoke_signed},
    program_error::ProgramError,
    pubkey::Pubkey,
    rent::Rent,
    system_instruction,
    sysvar::Sysvar,
};

solana_program::declare_id!("ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7");

solana_program::entrypoint!(process_instruction);

/// Seeds: lot `["item", seq_le]`, stake `["stake", owner]`.
pub const ITEM_SEED: &[u8] = b"item";
pub const STAKE_SEED: &[u8] = b"stake";

/// A bid inside the last `WINDOW_SECS` pushes the deadline to `now + EXTENSION_SECS`.
pub const WINDOW_SECS: i64 = 5;
pub const EXTENSION_SECS: i64 = 5;
/// Upper bound on clock extensions so an auction cannot be held open forever.
pub const MAX_EXTENSIONS: u16 = 60;

pub const DELEGATION_PROGRAM_ID: Pubkey =
    Pubkey::from_str_const("DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh");

/// The delegation program calls this back into the owner program on the base layer to hand a
/// delegated account back after `CommitAndUndelegate`. The discriminator is fixed by MagicBlock;
/// the payload is `borsh(Vec<Vec<u8>>)`, the seeds the account was delegated with.
pub const EXTERNAL_UNDELEGATE_DISCRIMINATOR: [u8; 8] = [196, 28, 41, 206, 48, 37, 51, 167];
pub const UNDELEGATE_BUFFER_TAG: &[u8] = b"undelegate-buffer";
pub const MAGIC_PROGRAM_ID: Pubkey =
    Pubkey::from_str_const("Magic11111111111111111111111111111111111111");
pub const MAGIC_CONTEXT_ID: Pubkey =
    Pubkey::from_str_const("MagicContext1111111111111111111111111111111");

/// Which PDA a delegation or commit refers to.
pub const KIND_ITEM: u8 = 0;
pub const KIND_STAKE: u8 = 1;

// ---------------------------------------------------------------------------------------------
// Lot state
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub seq: u64,
    pub seller: Pubkey,
    /// Current owner: the seller until settlement, the winning bidder afterwards.
    pub owner: Pubkey,
    pub high_bidder: Pubkey,
    pub title: [u8; 32],
    pub reserve: u64,
    pub min_increment: u64,
    pub high_bid: u64,
    pub ends_at: i64,
    pub extensions: u16,
    pub bids: u32,
    pub settled: bool,
    pub cancelled: bool,
}

impl Item {
    pub const LEN: usize = 180;

    pub fn new(
        seq: u64,
        seller: Pubkey,
        title: [u8; 32],
        reserve: u64,
        min_increment: u64,
        ends_at: i64,
    ) -> Self {
        Item {
            seq,
            seller,
            owner: seller,
            high_bidder: Pubkey::default(),
            title,
            reserve,
            min_increment,
            high_bid: 0,
            ends_at,
            extensions: 0,
            bids: 0,
            settled: false,
            cancelled: false,
        }
    }

    pub fn min_next_bid(&self) -> u64 {
        if self.high_bid == 0 {
            self.reserve
        } else {
            self.high_bid.saturating_add(self.min_increment)
        }
    }

    pub fn is_live(&self, now: i64) -> bool {
        !self.settled && !self.cancelled && now < self.ends_at
    }

    /// Applies an already funded bid. Returns the stake that must be refunded, if any.
    pub fn apply_bid(&mut self, bidder: Pubkey, amount: u64, now: i64) -> (Pubkey, u64) {
        let previous = (self.high_bidder, self.high_bid);
        self.high_bidder = bidder;
        self.high_bid = amount;
        self.bids = self.bids.saturating_add(1);
        // Last call: a bid inside the closing window moves the clock instead of ending the lot.
        if self.ends_at - now <= WINDOW_SECS && self.extensions < MAX_EXTENSIONS {
            self.ends_at = now + EXTENSION_SECS;
            self.extensions = self.extensions.saturating_add(1);
        }
        previous
    }

    pub fn to_bytes(&self) -> [u8; Item::LEN] {
        let mut out = [0u8; Item::LEN];
        let mut at = 0usize;
        let mut put = |bytes: &[u8], at: &mut usize| {
            out[*at..*at + bytes.len()].copy_from_slice(bytes);
            *at += bytes.len();
        };
        put(&self.seq.to_le_bytes(), &mut at);
        put(self.seller.as_ref(), &mut at);
        put(self.owner.as_ref(), &mut at);
        put(self.high_bidder.as_ref(), &mut at);
        put(&self.title, &mut at);
        put(&self.reserve.to_le_bytes(), &mut at);
        put(&self.min_increment.to_le_bytes(), &mut at);
        put(&self.high_bid.to_le_bytes(), &mut at);
        put(&self.ends_at.to_le_bytes(), &mut at);
        put(&self.extensions.to_le_bytes(), &mut at);
        put(&self.bids.to_le_bytes(), &mut at);
        put(&[self.settled as u8, self.cancelled as u8], &mut at);
        out
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, ProgramError> {
        if data.len() < Item::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        let u64_at = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap());
        let key_at = |at: usize| Pubkey::new_from_array(data[at..at + 32].try_into().unwrap());
        let mut title = [0u8; 32];
        title.copy_from_slice(&data[104..136]);
        Ok(Item {
            seq: u64_at(0),
            seller: key_at(8),
            owner: key_at(40),
            high_bidder: key_at(72),
            title,
            reserve: u64_at(136),
            min_increment: u64_at(144),
            high_bid: u64_at(152),
            ends_at: i64::from_le_bytes(data[160..168].try_into().unwrap()),
            extensions: u16::from_le_bytes(data[168..170].try_into().unwrap()),
            bids: u32::from_le_bytes(data[170..174].try_into().unwrap()),
            settled: data[174] != 0,
            cancelled: data[175] != 0,
        })
    }
}

/// A bidder's rollup-side balance. Native lamports are the credit; `total` is the accounting
/// number the UI shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stake {
    pub owner: Pubkey,
    pub total: u64,
}

impl Stake {
    pub const LEN: usize = 40;

    pub fn to_bytes(&self) -> [u8; Stake::LEN] {
        let mut out = [0u8; Stake::LEN];
        out[..32].copy_from_slice(self.owner.as_ref());
        out[32..40].copy_from_slice(&self.total.to_le_bytes());
        out
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, ProgramError> {
        if data.len() < Stake::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        Ok(Stake {
            owner: Pubkey::new_from_array(data[..32].try_into().unwrap()),
            total: u64::from_le_bytes(data[32..40].try_into().unwrap()),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Instructions
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastCallInstruction {
    /// [seller (signer, writable), item (writable), system_program]
    List {
        seq: u64,
        title: [u8; 32],
        reserve: u64,
        duration_secs: i64,
        min_increment: u64,
    },
    /// [owner (signer), stake (writable), item (writable), previous_stake (writable, when needed)]
    Bid { amount: u64 },
    /// [caller (signer), item (writable), seller_stake (writable), winner_stake (writable)]
    Settle,
    /// [seller (signer), item (writable)]
    Cancel,
    /// [owner (signer, writable), stake (writable), system_program]
    StakeInit { amount: u64 },
    /// [owner (signer, writable), stake (writable), system_program]
    StakeTopUp { amount: u64 },
    /// [owner (signer, writable), stake (writable), system_program]
    StakeWithdraw { amount: u64 },
    /// [payer (signer, writable), target (writable), owner_program, buffer, delegation_record,
    ///  delegation_metadata, delegation_program, system_program, (optional) validator]
    Delegate { kind: u8 },
    /// [payer (signer, writable), target (writable), magic_context, magic_program]
    CommitAndUndelegate { kind: u8 },
    /// [payer (signer, writable), target (writable), magic_context, magic_program]
    Commit { kind: u8 },
    /// Delegation-program callback on the base layer (never sent by a client):
    /// [delegated_account (writable), undelegate_buffer (writable, signer), payer (writable, signer),
    ///  system_program]
    Undelegate { pda_seeds: Vec<Vec<u8>> },
}

/// `borsh(Vec<Vec<u8>>)` without pulling in borsh: a u32 count, then a u32 length and that many
/// bytes per entry. A seed set is at most a few entries of at most 32 bytes, so cap both.
fn read_seed_vec(mut buf: &[u8]) -> Result<Vec<Vec<u8>>, ProgramError> {
    if buf.len() < 4 {
        return Err(ProgramError::InvalidInstructionData);
    }
    let count = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
    if count > 8 {
        return Err(ProgramError::InvalidInstructionData);
    }
    buf = &buf[4..];
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if buf.len() < 4 {
            return Err(ProgramError::InvalidInstructionData);
        }
        let len = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        if len > 64 || buf.len() < 4 + len {
            return Err(ProgramError::InvalidInstructionData);
        }
        out.push(buf[4..4 + len].to_vec());
        buf = &buf[4 + len..];
    }
    Ok(out)
}

impl LastCallInstruction {
    pub fn unpack(data: &[u8]) -> Result<Self, ProgramError> {
        if data.len() >= 8 && data[..8] == EXTERNAL_UNDELEGATE_DISCRIMINATOR {
            return Ok(LastCallInstruction::Undelegate {
                pda_seeds: read_seed_vec(&data[8..])?,
            });
        }
        let tag = *data.first().ok_or(ProgramError::InvalidInstructionData)?;
        let body = &data[1..];
        let need = |n: usize| -> Result<&[u8], ProgramError> {
            body.get(..n).ok_or(ProgramError::InvalidInstructionData)
        };
        let amount = |n: usize| -> Result<u64, ProgramError> {
            Ok(u64::from_le_bytes(need(n)?.try_into().unwrap()))
        };
        match tag {
            0 => {
                let bytes = need(64)?;
                let mut title = [0u8; 32];
                title.copy_from_slice(&bytes[8..40]);
                Ok(LastCallInstruction::List {
                    seq: u64::from_le_bytes(bytes[0..8].try_into().unwrap()),
                    title,
                    reserve: u64::from_le_bytes(bytes[40..48].try_into().unwrap()),
                    duration_secs: i64::from_le_bytes(bytes[48..56].try_into().unwrap()),
                    min_increment: u64::from_le_bytes(bytes[56..64].try_into().unwrap()),
                })
            }
            1 => Ok(LastCallInstruction::Bid { amount: amount(8)? }),
            2 => Ok(LastCallInstruction::Settle),
            3 => Ok(LastCallInstruction::Cancel),
            4 => Ok(LastCallInstruction::StakeInit { amount: amount(8)? }),
            5 => Ok(LastCallInstruction::StakeTopUp { amount: amount(8)? }),
            6 => Ok(LastCallInstruction::StakeWithdraw { amount: amount(8)? }),
            7 => Ok(LastCallInstruction::Delegate { kind: need(1)?[0] }),
            8 => Ok(LastCallInstruction::CommitAndUndelegate { kind: need(1)?[0] }),
            9 => Ok(LastCallInstruction::Commit { kind: need(1)?[0] }),
            _ => Err(ProgramError::InvalidInstructionData),
        }
    }
}

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    match LastCallInstruction::unpack(data)? {
        LastCallInstruction::List {
            seq,
            title,
            reserve,
            duration_secs,
            min_increment,
        } => process_list(program_id, accounts, seq, title, reserve, duration_secs, min_increment),
        LastCallInstruction::Bid { amount } => process_bid(program_id, accounts, amount),
        LastCallInstruction::Settle => process_settle(program_id, accounts),
        LastCallInstruction::Cancel => process_cancel(program_id, accounts),
        LastCallInstruction::StakeInit { amount } => process_stake_init(program_id, accounts, amount),
        LastCallInstruction::StakeTopUp { amount } => process_stake_top_up(program_id, accounts, amount),
        LastCallInstruction::StakeWithdraw { amount } => {
            process_stake_withdraw(program_id, accounts, amount)
        }
        LastCallInstruction::Delegate { kind } => process_delegate(program_id, accounts, kind),
        LastCallInstruction::CommitAndUndelegate { kind } => {
            process_commit(program_id, accounts, kind, true)
        }
        LastCallInstruction::Commit { kind } => process_commit(program_id, accounts, kind, false),
        LastCallInstruction::Undelegate { pda_seeds } => {
            process_undelegate_callback(program_id, accounts, pda_seeds)
        }
    }
}

/// Give the base-layer account back to this program.
///
/// The delegation program has already closed the delegated account into its delegation record and
/// stashed the committed bytes in the canonical undelegate buffer; it then CPIs here, signing as the
/// buffer and the record. We re-create the PDA (rent from the record), copy the committed state into
/// it and assign it to ourselves. The delegation program verifies afterwards that the state we wrote
/// is byte-identical to the committed state, then closes the buffer.
fn process_undelegate_callback(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    pda_seeds: Vec<Vec<u8>>,
) -> ProgramResult {
    let iter = &mut accounts.iter();
    let delegated = next_account_info(iter)?;
    let buffer = next_account_info(iter)?;
    let payer = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;

    if !buffer.is_signer || !payer.is_signer {
        msg!("undelegate callback: buffer and payer must sign");
        return Err(ProgramError::MissingRequiredSignature);
    }
    if buffer.owner != &DELEGATION_PROGRAM_ID {
        msg!("undelegate callback: buffer is not owned by the delegation program");
        return Err(ProgramError::InvalidAccountOwner);
    }
    if system_program.key != &solana_program::system_program::id() {
        return Err(ProgramError::IncorrectProgramId);
    }

    // The buffer must be the canonical one for this account, and the seeds handed back must be the
    // ones that rebuild this very account, so the callback cannot be pointed at another account.
    let (expected_buffer, _) = Pubkey::find_program_address(
        &[UNDELEGATE_BUFFER_TAG, delegated.key.as_ref()],
        &DELEGATION_PROGRAM_ID,
    );
    if buffer.key != &expected_buffer {
        msg!("undelegate callback: buffer is not canonical for this account");
        return Err(ProgramError::InvalidSeeds);
    }
    if pda_seeds.is_empty() || pda_seeds.len() > 2 {
        return Err(ProgramError::InvalidSeeds);
    }
    let seeds: Vec<&[u8]> = pda_seeds.iter().map(|s| s.as_slice()).collect();
    let (expected_pda, bump) = Pubkey::find_program_address(&seeds, program_id);
    if delegated.key != &expected_pda {
        msg!("undelegate callback: seeds do not rebuild this account");
        return Err(ProgramError::InvalidSeeds);
    }

    let space = buffer.data_len();
    let rent = Rent::get()?.minimum_balance(space);
    let mut seeds_with_bump: Vec<&[u8]> = seeds.clone();
    let bump_slice = [bump];
    seeds_with_bump.push(&bump_slice);
    let signers: &[&[&[u8]]] = &[&seeds_with_bump];

    if delegated.lamports() == 0 {
        invoke_signed(
            &system_instruction::create_account(
                payer.key,
                delegated.key,
                rent,
                space as u64,
                program_id,
            ),
            &[payer.clone(), delegated.clone(), system_program.clone()],
            signers,
        )?;
    } else {
        let top_up = rent.saturating_sub(delegated.lamports());
        if top_up > 0 {
            invoke(
                &system_instruction::transfer(payer.key, delegated.key, top_up),
                &[payer.clone(), delegated.clone(), system_program.clone()],
            )?;
        }
        invoke_signed(
            &system_instruction::allocate(delegated.key, space as u64),
            &[delegated.clone(), system_program.clone()],
            signers,
        )?;
        invoke_signed(
            &system_instruction::assign(delegated.key, program_id),
            &[delegated.clone(), system_program.clone()],
            signers,
        )?;
    }

    {
        let mut data = delegated.try_borrow_mut_data()?;
        let committed = buffer.try_borrow_data()?;
        if data.len() != committed.len() {
            msg!(
                "undelegate callback: space {} does not match committed {} bytes",
                data.len(),
                committed.len()
            );
            return Err(ProgramError::InvalidAccountData);
        }
        data.copy_from_slice(&committed);
    }

    msg!(
        "undelegated {:?} back to this program ({} bytes)",
        delegated.key,
        space
    );
    Ok(())
}

fn item_pda(program_id: &Pubkey, seq: u64) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[ITEM_SEED, &seq.to_le_bytes()], program_id)
}

fn stake_seeds(owner: &Pubkey) -> [u8; 32] {
    *owner.as_array()
}

fn load_item(program_id: &Pubkey, account: &AccountInfo) -> Result<Item, ProgramError> {
    if account.owner != program_id {
        msg!("lot account is not owned by this program");
        return Err(ProgramError::IncorrectProgramId);
    }
    let data = account.try_borrow_data()?;
    Item::from_bytes(&data)
}

fn store_item(account: &AccountInfo, item: &Item) -> ProgramResult {
    let mut data = account.try_borrow_mut_data()?;
    data[..Item::LEN].copy_from_slice(&item.to_bytes());
    Ok(())
}

fn load_stake(program_id: &Pubkey, account: &AccountInfo) -> Result<Stake, ProgramError> {
    if account.owner != program_id {
        msg!("stake account is not owned by this program");
        return Err(ProgramError::IncorrectProgramId);
    }
    let data = account.try_borrow_data()?;
    Stake::from_bytes(&data)
}

fn store_stake(account: &AccountInfo, stake: &Stake) -> ProgramResult {
    let mut data = account.try_borrow_mut_data()?;
    data[..Stake::LEN].copy_from_slice(&stake.to_bytes());
    Ok(())
}

fn process_list(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    seq: u64,
    title: [u8; 32],
    reserve: u64,
    duration_secs: i64,
    min_increment: u64,
) -> ProgramResult {
    let iter = &mut accounts.iter();
    let seller = next_account_info(iter)?;
    let item_account = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;

    if !seller.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if min_increment == 0 || duration_secs <= 0 {
        msg!("min_increment and duration_secs must be positive");
        return Err(ProgramError::InvalidInstructionData);
    }
    let (pda, bump) = item_pda(program_id, seq);
    if item_account.key != &pda {
        msg!("item account does not match the expected PDA");
        return Err(ProgramError::InvalidSeeds);
    }
    if !item_account.data_is_empty() {
        msg!("item already exists");
        return Err(ProgramError::AccountAlreadyInitialized);
    }

    let lamports = Rent::get()?.minimum_balance(Item::LEN);
    invoke_signed(
        &system_instruction::create_account(
            seller.key,
            &pda,
            lamports,
            Item::LEN as u64,
            program_id,
        ),
        &[seller.clone(), item_account.clone(), system_program.clone()],
        &[&[ITEM_SEED, &seq.to_le_bytes(), &[bump]]],
    )?;

    let now = Clock::get()?.unix_timestamp;
    let item = Item::new(
        seq,
        *seller.key,
        title,
        reserve,
        min_increment,
        now + duration_secs,
    );
    store_item(item_account, &item)?;
    msg!("listed #{} until {}", seq, item.ends_at);
    Ok(())
}

fn process_stake_init(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let iter = &mut accounts.iter();
    let owner = next_account_info(iter)?;
    let stake_account = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;

    if !owner.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let owner_bytes = stake_seeds(owner.key);
    let (pda, bump) = Pubkey::find_program_address(&[STAKE_SEED, &owner_bytes], program_id);
    if stake_account.key != &pda {
        msg!("stake account does not match the expected PDA");
        return Err(ProgramError::InvalidSeeds);
    }
    if !stake_account.data_is_empty() {
        msg!("stake already exists");
        return Err(ProgramError::AccountAlreadyInitialized);
    }
    let rent = Rent::get()?.minimum_balance(Stake::LEN);
    invoke_signed(
        &system_instruction::create_account(
            owner.key,
            &pda,
            rent,
            Stake::LEN as u64,
            program_id,
        ),
        &[owner.clone(), stake_account.clone(), system_program.clone()],
        &[&[STAKE_SEED, &owner_bytes, &[bump]]],
    )?;
    // The deposit rides on top of the rent the account already holds.
    if amount > 0 {
        invoke(
            &system_instruction::transfer(owner.key, &pda, amount),
            &[owner.clone(), stake_account.clone(), system_program.clone()],
        )?;
    }
    store_stake(
        stake_account,
        &Stake {
            owner: *owner.key,
            total: amount,
        },
    )?;
    msg!("stake for {} funded with {}", owner.key, amount);
    Ok(())
}

fn process_stake_top_up(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let iter = &mut accounts.iter();
    let owner = next_account_info(iter)?;
    let stake_account = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;

    if !owner.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let mut stake = load_stake(program_id, stake_account)?;
    if stake.owner != *owner.key {
        return Err(ProgramError::InvalidAccountData);
    }
    invoke(
        &system_instruction::transfer(owner.key, stake_account.key, amount),
        &[owner.clone(), stake_account.clone(), system_program.clone()],
    )?;
    stake.total = stake.total.saturating_add(amount);
    store_stake(stake_account, &stake)?;
    Ok(())
}

fn process_stake_withdraw(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let iter = &mut accounts.iter();
    let owner = next_account_info(iter)?;
    let stake_account = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;

    if !owner.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let mut stake = load_stake(program_id, stake_account)?;
    if stake.owner != *owner.key {
        return Err(ProgramError::InvalidAccountData);
    }
    if stake.total < amount || stake_account.lamports() < amount {
        msg!("not enough credit to withdraw");
        return Err(ProgramError::InsufficientFunds);
    }
    stake.total -= amount;
    store_stake(stake_account, &stake)?;
    **stake_account.try_borrow_mut_lamports()? -= amount;
    **owner.try_borrow_mut_lamports()? += amount;
    msg!("{} withdrew {}", owner.key, amount);
    Ok(())
}

fn process_bid(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let iter = &mut accounts.iter();
    let owner = next_account_info(iter)?;
    let stake_account = next_account_info(iter)?;
    let item_account = next_account_info(iter)?;
    let previous_stake = iter.next();

    if !owner.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let mut stake = load_stake(program_id, stake_account)?;
    if stake.owner != *owner.key {
        msg!("stake does not belong to the signer");
        return Err(ProgramError::InvalidAccountData);
    }
    let mut item = load_item(program_id, item_account)?;
    let now = Clock::get()?.unix_timestamp;

    if !item.is_live(now) {
        msg!("lot is closed");
        return Err(ProgramError::InvalidArgument);
    }
    if *owner.key == item.high_bidder {
        msg!("already the high bidder");
        return Err(ProgramError::InvalidArgument);
    }
    let minimum = item.min_next_bid();
    if amount < minimum {
        msg!("bid {} below minimum {}", amount, minimum);
        return Err(ProgramError::InsufficientFunds);
    }
    if stake.total < amount || stake_account.lamports() < amount {
        msg!("bidder credit is too low");
        return Err(ProgramError::InsufficientFunds);
    }

    // Refund the standing high bid to the stake that placed it.
    let (previous_key, previous_amount) = (item.high_bidder, item.high_bid);
    if previous_amount > 0 {
        let recipient = match previous_stake {
            Some(acc) if acc.is_writable => {
                let previous = load_stake(program_id, acc)?;
                if previous.owner != previous_key {
                    msg!("refund account does not belong to the previous bidder");
                    return Err(ProgramError::InvalidAccountData);
                }
                acc
            }
            _ => {
                msg!("previous bidder stake missing; refund would be lost");
                return Err(ProgramError::InvalidAccountData);
            }
        };
        **item_account.try_borrow_mut_lamports()? -= previous_amount;
        **recipient.try_borrow_mut_lamports()? += previous_amount;
        let mut previous = load_stake(program_id, recipient)?;
        previous.total = previous.total.saturating_add(previous_amount);
        store_stake(recipient, &previous)?;
    }

    // Move the new bid into the lot's escrow.
    stake.total -= amount;
    store_stake(stake_account, &stake)?;
    **stake_account.try_borrow_mut_lamports()? -= amount;
    **item_account.try_borrow_mut_lamports()? += amount;

    let _ = item.apply_bid(*owner.key, amount, now);
    store_item(item_account, &item)?;
    msg!(
        "bid {} by {} (bids={}, ends_at={}, extensions={})",
        amount,
        owner.key,
        item.bids,
        item.ends_at,
        item.extensions
    );
    Ok(())
}

fn process_settle(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let iter = &mut accounts.iter();
    let caller = next_account_info(iter)?;
    let item_account = next_account_info(iter)?;
    let seller_stake = next_account_info(iter)?;
    let winner_stake = next_account_info(iter)?;

    if !caller.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let mut item = load_item(program_id, item_account)?;
    let now = Clock::get()?.unix_timestamp;

    if item.settled || item.cancelled {
        msg!("lot is already closed");
        return Err(ProgramError::InvalidArgument);
    }
    if now < item.ends_at {
        msg!("auction runs until {}", item.ends_at);
        return Err(ProgramError::InvalidArgument);
    }

    item.settled = true;
    if item.high_bid == 0 {
        item.owner = item.seller;
        store_item(item_account, &item)?;
        msg!("#{} ended unsold", item.seq);
        return Ok(());
    }

    let mut winner = load_stake(program_id, winner_stake)?;
    if winner.owner != item.high_bidder {
        msg!("winner stake does not belong to the high bidder");
        return Err(ProgramError::InvalidAccountData);
    }
    let mut seller = load_stake(program_id, seller_stake)?;
    if seller.owner != item.seller {
        msg!("seller stake does not belong to the seller");
        return Err(ProgramError::InvalidAccountData);
    }

    // Escrow to the seller's rollup balance, lot to the winner. No fee is taken.
    **item_account.try_borrow_mut_lamports()? -= item.high_bid;
    **seller_stake.try_borrow_mut_lamports()? += item.high_bid;
    seller.total = seller.total.saturating_add(item.high_bid);
    store_stake(seller_stake, &seller)?;
    let _ = &mut winner;
    item.owner = item.high_bidder;
    store_item(item_account, &item)?;
    msg!("#{} sold to {} for {}", item.seq, item.owner, item.high_bid);
    Ok(())
}

fn process_cancel(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let iter = &mut accounts.iter();
    let seller = next_account_info(iter)?;
    let item_account = next_account_info(iter)?;

    if !seller.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    let mut item = load_item(program_id, item_account)?;
    if seller.key != &item.seller {
        return Err(ProgramError::InvalidAccountData);
    }
    if item.high_bid != 0 || item.settled || item.cancelled {
        msg!("only an untouched lot can be withdrawn");
        return Err(ProgramError::InvalidArgument);
    }
    item.cancelled = true;
    store_item(item_account, &item)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Ephemeral Rollup plumbing
// ---------------------------------------------------------------------------------------------

/// Seeds and bump for a delegated PDA, read from its own data.
fn target_seeds(
    program_id: &Pubkey,
    kind: u8,
    account: &AccountInfo,
) -> Result<(Vec<u8>, Vec<Vec<u8>>, u8), ProgramError> {
    let data = account.try_borrow_data()?;
    let buffered;
    let bytes: &[u8] = match kind {
        KIND_ITEM => {
            if data.len() < Item::LEN {
                return Err(ProgramError::InvalidAccountData);
            }
            buffered = Item::from_bytes(&data)?.seq.to_le_bytes().to_vec();
            &buffered
        }
        KIND_STAKE => {
            if data.len() < Stake::LEN {
                return Err(ProgramError::InvalidAccountData);
            }
            buffered = Stake::from_bytes(&data)?.owner.to_bytes().to_vec();
            &buffered
        }
        _ => return Err(ProgramError::InvalidInstructionData),
    };
    let tag: &[u8] = if kind == KIND_ITEM { ITEM_SEED } else { STAKE_SEED };
    let (_, bump) = Pubkey::find_program_address(&[tag, bytes], program_id);
    let _ = program_id;
    Ok((tag.to_vec(), vec![tag.to_vec(), bytes.to_vec()], bump))
}

fn process_delegate(program_id: &Pubkey, accounts: &[AccountInfo], kind: u8) -> ProgramResult {
    let iter = &mut accounts.iter();
    let payer = next_account_info(iter)?;
    let target = next_account_info(iter)?;
    let owner_program = next_account_info(iter)?;
    let buffer = next_account_info(iter)?;
    let delegation_record = next_account_info(iter)?;
    let delegation_metadata = next_account_info(iter)?;
    let delegation_program = next_account_info(iter)?;
    let system_program = next_account_info(iter)?;
    let validator_account = iter.next();

    if !payer.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if owner_program.key != program_id {
        return Err(ProgramError::IncorrectProgramId);
    }
    if delegation_program.key != &DELEGATION_PROGRAM_ID {
        msg!("wrong delegation program");
        return Err(ProgramError::IncorrectProgramId);
    }

    let (_, seeds, bump) = target_seeds(program_id, kind, target)?;
    let (expected, _) = Pubkey::find_program_address(&seeds.iter().map(|s| s.as_slice()).collect::<Vec<_>>(), program_id);
    if target.key != &expected {
        msg!("account does not match its seeds");
        return Err(ProgramError::InvalidSeeds);
    }
    let mut signer_seeds: Vec<&[u8]> = seeds.iter().map(|s| s.as_slice()).collect();
    let bump_bytes = [bump];
    signer_seeds.push(&bump_bytes);
    let target_signer: &[&[u8]] = &signer_seeds;

    let buffer_tag = b"buffer";
    let buffer_seeds: [&[u8]; 2] = [buffer_tag, target.key.as_ref()];
    let (buffer_key, buffer_bump) = Pubkey::find_program_address(&buffer_seeds, program_id);
    if buffer.key != &buffer_key {
        msg!("wrong delegation buffer");
        return Err(ProgramError::InvalidSeeds);
    }
    let buffer_bump_bytes = [buffer_bump];
    let buffer_signer: [&[u8]; 3] = [buffer_tag, target.key.as_ref(), &buffer_bump_bytes];

    let data_len = target.data_len();

    // 1. Buffer the state, 2. zero the account, 3. hand it to the delegation program.
    invoke_signed(
        &system_instruction::create_account(payer.key, buffer.key, 0, data_len as u64, program_id),
        &[payer.clone(), buffer.clone(), system_program.clone()],
        &[&buffer_signer],
    )?;
    {
        let target_data = target.try_borrow_data()?;
        let mut buffer_data = buffer.try_borrow_mut_data()?;
        buffer_data.copy_from_slice(&target_data);
    }
    {
        let mut target_data = target.try_borrow_mut_data()?;
        target_data.fill(0);
    }
    target.assign(system_program.key);
    invoke_signed(
        &system_instruction::assign(target.key, &DELEGATION_PROGRAM_ID),
        &[target.clone(), system_program.clone()],
        &[target_signer],
    )?;

    // Delegate: discriminator 0 (u64 LE), then borsh(commit_frequency_ms, seeds, validator).
    let mut data = Vec::with_capacity(96);
    data.extend_from_slice(&0u64.to_le_bytes());
    // u32::MAX is the documented default: the validator only commits when we ask it to.
    data.extend_from_slice(&u32::MAX.to_le_bytes());
    data.extend_from_slice(&(seeds.len() as u32).to_le_bytes());
    for seed in &seeds {
        data.extend_from_slice(&(seed.len() as u32).to_le_bytes());
        data.extend_from_slice(seed);
    }
    match validator_account {
        Some(validator) => {
            data.push(1);
            data.extend_from_slice(validator.key.as_ref());
        }
        None => data.push(0),
    }
    invoke_signed(
        &solana_program::instruction::Instruction {
            program_id: DELEGATION_PROGRAM_ID,
            accounts: vec![
                solana_program::instruction::AccountMeta::new(*payer.key, true),
                solana_program::instruction::AccountMeta::new(*target.key, true),
                solana_program::instruction::AccountMeta::new_readonly(*owner_program.key, false),
                solana_program::instruction::AccountMeta::new(*buffer.key, false),
                solana_program::instruction::AccountMeta::new(*delegation_record.key, false),
                solana_program::instruction::AccountMeta::new(*delegation_metadata.key, false),
                solana_program::instruction::AccountMeta::new_readonly(*system_program.key, false),
            ],
            data,
        },
        &[
            payer.clone(),
            target.clone(),
            owner_program.clone(),
            buffer.clone(),
            delegation_record.clone(),
            delegation_metadata.clone(),
            system_program.clone(),
        ],
        &[target_signer],
    )?;

    // 4. Close the buffer and return its lamports.
    buffer.realloc(0, false)?;
    buffer.assign(system_program.key);
    let buffer_lamports = buffer.lamports();
    if buffer_lamports > 0 {
        invoke_signed(
            &system_instruction::transfer(buffer.key, payer.key, buffer_lamports),
            &[buffer.clone(), payer.clone(), system_program.clone()],
            &[&buffer_signer],
        )?;
    }

    msg!("delegated {:?} to the rollup", target.key);
    Ok(())
}

fn process_commit(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    kind: u8,
    undelegate: bool,
) -> ProgramResult {
    let iter = &mut accounts.iter();
    let payer = next_account_info(iter)?;
    let target = next_account_info(iter)?;
    let magic_context = next_account_info(iter)?;
    let magic_program = next_account_info(iter)?;

    if !payer.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    if magic_context.key != &MAGIC_CONTEXT_ID || magic_program.key != &MAGIC_PROGRAM_ID {
        msg!("wrong magic context or program");
        return Err(ProgramError::IncorrectProgramId);
    }
    let (_, seeds, _) = target_seeds(program_id, kind, target)?;
    let (expected, _) = Pubkey::find_program_address(
        &seeds.iter().map(|s| s.as_slice()).collect::<Vec<_>>(),
        program_id,
    );
    if target.key != &expected {
        msg!("unexpected account");
        return Err(ProgramError::InvalidSeeds);
    }

    // bincode(MagicBlockInstruction::{ScheduleCommit, ScheduleCommitAndUndelegate}).
    let mut data = Vec::with_capacity(4);
    data.extend_from_slice(&(if undelegate { 2u32 } else { 1u32 }).to_le_bytes());
    invoke(
        &solana_program::instruction::Instruction {
            program_id: MAGIC_PROGRAM_ID,
            accounts: vec![
                solana_program::instruction::AccountMeta::new(*payer.key, true),
                solana_program::instruction::AccountMeta::new(*magic_context.key, false),
                solana_program::instruction::AccountMeta::new(*target.key, false),
            ],
            data,
        },
        &[
            payer.clone(),
            magic_context.clone(),
            magic_program.clone(),
            target.clone(),
        ],
    )?;
    msg!(
        "requested {} for {:?}",
        if undelegate { "commit + undelegate" } else { "commit" },
        target.key
    );
    Ok(())
}

pub fn decode_item(data: &[u8]) -> Result<Item, ProgramError> {
    Item::from_bytes(data)
}

pub fn decode_stake(data: &[u8]) -> Result<Stake, ProgramError> {
    Stake::from_bytes(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Item {
        Item::new(1, Pubkey::new_from_array([1u8; 32]), [7u8; 32], 10, 5, 1_000)
    }

    #[test]
    fn item_round_trips_through_its_wire_format() {
        let item = sample();
        let bytes = item.to_bytes();
        assert_eq!(bytes.len(), Item::LEN);
        assert_eq!(Item::from_bytes(&bytes).unwrap(), item);
    }

    #[test]
    fn stake_round_trips_through_its_wire_format() {
        let stake = Stake {
            owner: Pubkey::new_from_array([3u8; 32]),
            total: 42,
        };
        let bytes = stake.to_bytes();
        assert_eq!(bytes.len(), Stake::LEN);
        assert_eq!(Stake::from_bytes(&bytes).unwrap(), stake);
    }

    #[test]
    fn instruction_decoding_round_trips() {
        let mut data = vec![0u8];
        data.extend_from_slice(&7u64.to_le_bytes());
        data.extend_from_slice(&[1u8; 32]);
        data.extend_from_slice(&50u64.to_le_bytes());
        data.extend_from_slice(&600i64.to_le_bytes());
        data.extend_from_slice(&10u64.to_le_bytes());
        assert_eq!(
            LastCallInstruction::unpack(&data).unwrap(),
            LastCallInstruction::List {
                seq: 7,
                title: [1u8; 32],
                reserve: 50,
                duration_secs: 600,
                min_increment: 10,
            }
        );
        let mut bid = vec![1u8];
        bid.extend_from_slice(&25u64.to_le_bytes());
        assert_eq!(
            LastCallInstruction::unpack(&bid).unwrap(),
            LastCallInstruction::Bid { amount: 25 }
        );
        assert_eq!(
            LastCallInstruction::unpack(&[2]).unwrap(),
            LastCallInstruction::Settle
        );
        assert_eq!(
            LastCallInstruction::unpack(&[7, 1]).unwrap(),
            LastCallInstruction::Delegate { kind: KIND_STAKE }
        );
        assert!(LastCallInstruction::unpack(&[42]).is_err());
    }

    #[test]
    fn the_delegation_callback_is_recognised_by_its_discriminator() {
        // [196, 28, 41, 206, 48, 37, 51, 167] + borsh(vec![b"item", seq_le])
        let mut data = EXTERNAL_UNDELEGATE_DISCRIMINATOR.to_vec();
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&4u32.to_le_bytes());
        data.extend_from_slice(b"item");
        data.extend_from_slice(&8u32.to_le_bytes());
        data.extend_from_slice(&202u64.to_le_bytes());
        match LastCallInstruction::unpack(&data).unwrap() {
            LastCallInstruction::Undelegate { pda_seeds } => {
                assert_eq!(pda_seeds, vec![b"item".to_vec(), 202u64.to_le_bytes().to_vec()]);
            }
            other => panic!("expected Undelegate, got {other:?}"),
        }
    }

    #[test]
    fn a_truncated_callback_payload_is_rejected() {
        let mut data = EXTERNAL_UNDELEGATE_DISCRIMINATOR.to_vec();
        data.extend_from_slice(&1u32.to_le_bytes()); // one seed promised
        data.extend_from_slice(&32u32.to_le_bytes()); // 32 bytes promised
        data.extend_from_slice(b"item"); // four delivered
        assert!(LastCallInstruction::unpack(&data).is_err());
    }

    #[test]
    fn first_bid_must_clear_the_reserve() {
        assert_eq!(sample().min_next_bid(), 10);
    }

    #[test]
    fn later_bids_step_by_the_increment() {
        let mut item = sample();
        item.high_bid = 40;
        item.high_bidder = Pubkey::new_from_array([9u8; 32]);
        assert_eq!(item.min_next_bid(), 45);
    }

    #[test]
    fn a_bid_before_the_window_leaves_the_clock_alone() {
        let mut item = sample();
        let (previous_key, previous_amount) =
            item.apply_bid(Pubkey::new_from_array([2u8; 32]), 10, 900);
        assert_eq!(previous_key, Pubkey::default());
        assert_eq!(previous_amount, 0);
        assert_eq!(item.ends_at, 1_000);
        assert_eq!(item.extensions, 0);
        assert_eq!(item.bids, 1);
    }

    #[test]
    fn a_snipe_extends_the_clock() {
        let mut item = sample();
        item.apply_bid(Pubkey::new_from_array([2u8; 32]), 10, 997);
        assert_eq!(item.ends_at, 1_002);
        assert_eq!(item.extensions, 1);
        item.apply_bid(Pubkey::new_from_array([3u8; 32]), 15, 1_000);
        assert_eq!(item.ends_at, 1_005);
        assert_eq!(item.extensions, 2);
    }

    #[test]
    fn extensions_are_capped() {
        let mut item = sample();
        item.extensions = MAX_EXTENSIONS;
        item.apply_bid(Pubkey::new_from_array([2u8; 32]), 10, 999);
        assert_eq!(item.ends_at, 1_000);
        assert_eq!(item.extensions, MAX_EXTENSIONS);
    }

    #[test]
    fn a_long_war_never_breaks_its_invariants() {
        // Deterministic pseudo-random walk over 500 bids: the properties the demo relies on must hold
        // at every step, not just in the cases above.
        let mut seed: u64 = 0x9E3779B97F4A7C15;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as i64
        };
        let mut item = sample();
        let mut clock = 900i64;
        let mut last_end = item.ends_at;
        let mut bidder_count = 0u64;
        for _ in 0..500 {
            clock += next() % 4; // 0..3 s per step, so bids land inside and outside the window
            if clock >= item.ends_at {
                break; // the lot closed: nothing may extend it any more
            }
            let bidder = Pubkey::new_from_array([(bidder_count % 7 + 1) as u8; 32]);
            let amount = item.min_next_bid();
            let (previous_key, previous_amount) = item.apply_bid(bidder, amount, clock);
            assert_eq!(item.high_bid, amount, "high bid follows the winning bid");
            assert_eq!(item.high_bidder, bidder);
            assert!(item.ends_at >= last_end, "the clock never runs backwards");
            assert!(item.extensions <= MAX_EXTENSIONS);
            if clock >= item.ends_at - WINDOW_SECS {
                assert!(previous_amount == 0 || previous_key != Pubkey::default());
            }
            last_end = item.ends_at;
            bidder_count += 1;
        }
        assert!(item.bids > 0);
        assert_eq!(item.bids as u64, bidder_count);
    }

    #[test]
    fn the_clock_only_moves_inside_the_window() {
        let mut item = sample();
        item.ends_at = 1_000;
        item.apply_bid(Pubkey::new_from_array([2u8; 32]), 10, 1_000 - WINDOW_SECS - 1);
        assert_eq!(item.ends_at, 1_000, "a bid outside the window leaves the clock alone");
        assert_eq!(item.extensions, 0);
        item.apply_bid(Pubkey::new_from_array([3u8; 32]), 15, 1_000 - WINDOW_SECS);
        assert_eq!(item.ends_at, 1_000 - WINDOW_SECS + EXTENSION_SECS);
        assert_eq!(item.extensions, 1);
    }

    #[test]
    fn liveness_follows_the_clock() {
        let item = sample();
        assert!(item.is_live(999));
        assert!(!item.is_live(1_000));
        let mut settled = sample();
        settled.settled = true;
        assert!(!settled.is_live(500));
    }
}
