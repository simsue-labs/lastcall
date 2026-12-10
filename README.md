# LastCall

**A zero-fee, real-time auction house for entertainment collectibles, built on a MagicBlock Ephemeral Rollup.**

Opening-night stubs, signed premiere prints, 35mm reels — the things fans actually fight over. LastCall
turns each lot into an on-chain asset that is listed on Solana, delegated into an Ephemeral Rollup, and
then bid on with sub-second finality. Every bid that lands inside the closing window pushes the deadline
forward ("last call"), so a snipe never ends an auction: the clock only stops when nobody answers. When
the hammer falls, the winning state is committed back to Solana.

Built for **Solana Blitz v11 — Play the Market: Entertainment Finance**.

```
list ──▶ delegate ──▶ ⚡ bid · bid · bid · snipe · snipe ⚡ ──▶ settle ──▶ commit + undelegate
(base)                (Ephemeral Rollup: zero fees, 10 ms)                  (base)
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

Two accounts, one file of Rust (`src/lib.rs`, no dependencies beyond `solana-program`).

- **Lot** (`["item", seq_le]`) — seller, owner, title, reserve, increment, high bidder, high bid, deadline,
  extension count. The lot account itself escrows the standing high bid, so the money is always visible
  on chain.
- **Stake** (`["stake", owner]`) — a bidder's rollup-side balance. Bids move lamports **between two
  delegated accounts** instead of writing a wallet the rollup is not allowed to touch. Cash leaves to a
  real wallet on the base layer, after undelegation.

Instructions: `List`, `Bid`, `Settle`, `Cancel`, `StakeInit`, `StakeTopUp`, `StakeWithdraw`,
`Delegate`, `Commit`, `CommitAndUndelegate`.

Rules enforced on chain:

- first bid ≥ reserve, later bids ≥ high bid + increment;
- the standing high bid is refunded in the same instruction that replaces it;
- **a bid inside the last 5 s sets the deadline to `now + 5 s`** (max 60 extensions), so the auction
  cannot be sniped shut;
- only the seller can cancel, and only before the reserve is met;
- settlement is permissionless once the clock has passed: the lot goes to the winner, the escrow to the
  seller, and **no fee is taken by anyone**;
- 10 unit tests cover the wire format, the minimum-bid ladder, the last-call extension, the extension
  cap and the clock rules.

### Ephemeral Rollup integration

No SDK is used for the rollup plumbing; the two CPIs are implemented from the published wire format so the
whole thing is auditable in one place:

- **Delegate** — buffer the account, zero it, hand it to the delegation program
  (`DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh`), CPI `Delegate` with
  `borsh(commit_frequency_ms = u32::MAX, seeds, validator)`, close the buffer.
- **Commit / CommitAndUndelegate** — CPI to the magic program (`Magic11111111111111111111111111111111111111`)
  with the scheduled-commit instruction for the accounts held in the rollup.

## Quickstart

```bash
# build (needs the Solana platform tools; see EVIDENCE.md for this machine's exact setup)
cargo build-sbf --arch v3

# run the two-phase demo against devnet
npm install                 # the demo client uses @solana/web3.js
node run.mjs battle --seq 202 --duration 40   # open a lot, delegate, fight over it in the rollup
node run.mjs close  --seq 202                 # settle, undelegate, verify on Solana
```

`battle` prints every rollup transaction as it lands; `close` settles the lot, asks the validator to
commit and undelegate, and then reads the account back from Solana to prove the result.

## Live on devnet

| | |
|---|---|
| program | `ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7` |
| deploy tx | [`258GnRWC…frSGP`](https://explorer.solana.com/tx/258GnRWCMN5LRbXzX4Eekf2WXiG7qPvzTWT55iX1icQKk56VnFtw7bFKJA3xraP1Vyhn9WHCf9W5PhQYTsmfrSGP?cluster=devnet) |
| rollup | `devnet-as.magicblock.app` (`MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57`) |

A full run is recorded in [`EVIDENCE.md`](EVIDENCE.md): six rollup transactions, two
last-call extensions, a settlement, and the lot read back from Solana with `settled = true` and the
winner as owner.

## Status and known limits

Working end to end on devnet: listing, delegation, a zero-fee bidding war with automatic refunds and
anti-snipe extensions, settlement inside the rollup, and the committed result readable on Solana.

Open: the delegation program has not yet handed account *ownership* back to the program after
`CommitAndUndelegate` — the state itself commits (verified), the handback is still pending, so the base
account is still owned by the delegation program. Short of the deadline this is the next thing to close.

## Repository layout

```
lib.rs            the program (one file, no dependencies beyond solana-program) — move to src/lib.rs
Cargo.toml        build manifest
lastcall.mjs      instruction builders, PDAs, state decoder
run.mjs           two-phase demo driver (battle / close)
EVIDENCE.md       devnet proof: transactions, base-layer state, toolchain notes
```

## Licence

MIT — see [LICENSE](LICENSE).
