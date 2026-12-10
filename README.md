# LastCall

**A zero-fee, real-time auction house for entertainment collectibles, built on a MagicBlock Ephemeral Rollup.**

Opening-night stubs, signed premiere prints, 35mm reels — the things fans actually fight over. LastCall
turns each lot into an on-chain asset that is listed on Solana, delegated into an Ephemeral Rollup, and
then bid on with sub-second finality. Every bid that lands inside the closing window pushes the deadline
forward ("last call"), so a snipe never ends an auction: the clock only stops when nobody answers. When
the hammer falls, the winning state is committed back to Solana and the account is handed back to the
program.

Built for **Solana Blitz v11 — Play the Market: Entertainment Finance**.

**[▶ Live replay of the recorded auction](https://simsue-labs.github.io/lastcall/)** · **[90-second demo](https://simsue-labs.github.io/lastcall/lastcall-demo.mp4)** — ten rollup
transactions, six last-call extensions, settlement, and the handback to Solana, in the browser.

```
list ──▶ delegate ──▶ ⚡ bid · bid · bid · snipe · snipe ⚡ ──▶ settle ──▶ commit + undelegate
(base)                (Ephemeral Rollup: zero fees, 10 ms)                  (base, handed back)
```

## Why a rollup and not the base layer

An auction that matters is decided in its last five seconds. On the base layer every answer to a snipe
costs a fee and waits a block; a bidding war is a fee war. Inside the rollup the same war is free and
instant, so the game becomes about the clock instead of the gas:

| | base layer | LastCall on a rollup |
|---|---|---|
| bid → state transition | ~400 ms slot + fee | ~10 ms, **0 fee** |
| answering a snipe | pay again | free |
| 6-bid war in 40 s | 6 fees, 6 blocks | 6 transactions, no fees |

## Protocol

Two accounts, one file of Rust (`lib.rs`, no dependencies beyond `solana-program`).

- **Lot** (`["item", seq_le]`) — seller, owner, title, reserve, increment, high bidder, high bid, deadline,
  extension count. The lot account itself escrows the standing high bid, so the money is always visible
  on chain.
- **Stake** (`["stake", owner]`) — a bidder's rollup-side balance. Bids move lamports **between two
  delegated accounts** instead of writing a wallet the rollup is not allowed to touch. Cash leaves to a
  real wallet on the base layer, after undelegation.

Instructions: `List`, `Bid`, `Settle`, `Cancel`, `StakeInit`, `StakeTopUp`, `StakeWithdraw`,
`Delegate`, `Commit`, `CommitAndUndelegate`, and the delegation program's `Undelegate` callback
(discriminator `[196, 28, 41, 206, 48, 37, 51, 167]`).

Rules enforced on chain:

- first bid ≥ reserve, later bids ≥ high bid + increment;
- the standing high bid is refunded in the same instruction that replaces it;
- **a bid inside the last 5 s sets the deadline to `now + 5 s`** (max 60 extensions), so the auction
  cannot be sniped shut;
- only the seller can cancel, and only before the reserve is met;
- settlement is permissionless once the clock has passed: the lot goes to the winner, the escrow to the
  seller, and **no fee is taken by anyone**;
- 14 unit tests cover the wire format, the minimum-bid ladder, the last-call extension, the extension
  cap, the clock rules, and the undelegation callback's payload.

### Ephemeral Rollup integration

No SDK is used for the rollup plumbing; the CPIs are implemented from the published wire format so the
whole thing is auditable in one place:

- **Delegate** — buffer the account, zero it, hand it to the delegation program
  (`DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh`), close the buffer.
- **Commit / CommitAndUndelegate** — CPI to the magic program (`Magic11111111111111111111111111111111111111`)
  with the scheduled-commit instruction for the accounts held in the rollup.
- **Undelegate callback** — the delegation program calls back into this program on the base layer with
  discriminator `[196, 28, 41, 206, 48, 37, 51, 167]` and the seeds the account was delegated with. The
  handler checks the canonical `undelegate-buffer` PDA and the seeds, re-creates the PDA with rent from
  the delegation record, copies the committed bytes in, and assigns the account back to this program.
  Without it the base transaction reverts with `InvalidInstructionData` and the account stays owned by
  the delegation program — see `EVIDENCE.md` §4 for the failing and the fixed transaction.

## Custody, fees, and the extension cap

**Who holds the money.** A bidder's `Stake` PDA is owned by this program and seeded by the bidder's own
key (`["stake", owner]`), so nobody else can act on it: `StakeTopUp` and `StakeWithdraw` require the owner
as a signer, and the lamports inside can only move through `Bid`/`Settle`, which the program controls. A
bid moves lamports from the bidder's stake into the lot's escrow (the lot account itself) and refunds the
previous high bid in the same instruction; the escrow leaves only at settlement, to the seller's stake.
Withdrawal to a real wallet is a base-layer instruction after the stake has been undelegated — the rollup
never touches a wallet it does not own.

**What "zero fee" means.** Bidding is free: every bid is a rollup transaction with `fee = 0`, and
answering a snipe costs nothing. Listing a lot, delegating it, and the final commit/undelegate are
ordinary Solana transactions paid by the seller at base-layer rates — a few thousand lamports on devnet.

**The extension cap.** Each bid inside the closing window moves the hammer 5 s, up to 60 times. The cap
is what bounds the auction: past it the clock is at most five minutes beyond the last extension and no
further bid can move it, so a seller cannot hold a lot open forever and a bidder cannot keep resetting
the clock indefinitely. Within the cap, sniping cannot end the auction — that is the mechanic.

**Settlement once.** `Settle` requires the lot to be live-less (`Clock` past `deadline`), not already
`settled`, and not cancelled; the first call flips `settled = true`, moves the escrow and assigns the
item to the winner, so a second call fails on the flag, not on a race.

## Quickstart

```bash
# build (needs the Solana platform tools; see EVIDENCE.md §5 for this machine's exact setup)
cargo build-sbf --arch v3

# run the two-phase demo against devnet
npm install
node run.mjs battle --seq 401 --duration 30   # open a lot, delegate, fight over it in the rollup
node run.mjs close  --seq 401                 # settle, undelegate, verify on Solana
```

`battle` prints every rollup transaction as it lands; `close` settles the lot, asks the validator to
commit and undelegate, and then reads the account back from Solana to prove the result — including that
the account owner is this program again.

## Live on devnet

| | |
|---|---|
| program | `ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7` |
| deploy tx | [`258GnRWC…frSGP`](https://explorer.solana.com/tx/258GnRWCMN5LRbXzX4Eekf2WXiG7qPvzTWT55iX1icQKk56VnFtw7bFKJA3xraP1Vyhn9WHCf9W5PhQYTsmfrSGP?cluster=devnet) |
| upgrade (undelegate callback) | [`48nHfPVx…Cq4RT`](https://explorer.solana.com/tx/48nHfPVxGGP9GhrAqb73B6i5epbqPFs1kedPvQH6uYG541rUWTxDQyzhfqFJzM4TPmzZ5c66KMf1wDhkRdtCq4RT?cluster=devnet) |
| rollup | `devnet-as.magicblock.app` (`MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57`) |
| auction #401 | lot `DtPP9nL9YGm2CKb6CYjDTzmK7QCqRMqG5ThSXgsKDnTt` |
| handback tx | [`CUjNh6wR…hkS1`](https://explorer.solana.com/tx/CUjNh6wRzMDbKW3rx23NhSNow1MH8VBU2TCdXp1VXgpUqfQ1bR3VENEgzMZfgeXi9SuAe8GgksKRrLHoYB2hkS1?cluster=devnet) |

Two independent runs are recorded in [`EVIDENCE.md`](EVIDENCE.md): ten rollup transactions, six last-call
extensions, a settlement, the base-layer transaction whose log reads
`undelegated … back to this program`, and the lot read back from Solana with `settled = true`, the winner
as owner, and the account owned by this program.

## Status

Working end to end on devnet: listing, delegation, a zero-fee bidding war with automatic refunds and
anti-snipe extensions, settlement inside the rollup, and the committed result handed back to Solana —
owner, data and all.

## Repository layout

```
lib.rs            the program (one file, no dependencies beyond solana-program)
Cargo.toml            build manifest
lastcall.mjs   instruction builders, PDAs, state decoder
run.mjs        two-phase demo driver (battle / close)
index.html       browser replay of the recorded auction (live devnet read too)
EVIDENCE.md      devnet proof: transactions, callback logs, base-layer state, toolchain notes
SUBMISSION.md         what this is, for the Blitz v11 submission form
```

## Licence

MIT — see [LICENSE](LICENSE).
