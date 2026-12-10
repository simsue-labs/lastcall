# Submission kit — Solana Blitz v11 (MagicBlock)

Everything needed to fill `build.magicblock.app/?event=18&stage=blitz` the minute the window opens
(2026-12-15 19:00 KST). Fields follow the form's required/optional list: project website, public GitHub
repo, pitch & demo video, explorer link, on-chain addresses.

## Field by field

**Project name** — LastCall

**One-liner (≤120 chars)** —
A zero-fee, real-time auction house on an Ephemeral Rollup, where a snipe never ends the auction.

**Short description (form "About", ~500 chars)** —
LastCall is an auction house for entertainment collectibles — opening-night stubs, signed premiere
prints, 35 mm reels — where the last five seconds are the whole game. The lot is listed on Solana,
delegated into a MagicBlock Ephemeral Rollup, and bid on there with zero fees and ~10 ms finality; every
bid inside the closing window moves the hammer five seconds out, so a snipe never ends an auction.
Settlement happens inside the rollup, then the state is committed and the account handed back to Solana.

**Long description (form body)**

> ### The problem
> Online auctions for the things fans fight over are decided by latency, not by willingness to pay. On a
> base layer every answer to a last-second bid costs a fee and waits for a block, so the winner is whoever
> pays the most gas. Auction houses hide this behind centralised servers and a "5 minute rule" of their
> own making.
>
> ### What LastCall does
> Each lot is a Solana account listing a collectible: seller, title, reserve, minimum increment, deadline.
> The lot is delegated into a MagicBlock Ephemeral Rollup. Bidding happens there: a bid is a transfer
> between two delegated accounts (the lot's escrow and the bidder's `Stake` PDA), so it is instant,
> free, and needs no wallet write the rollup is not allowed to make. A bid inside the last five seconds
> sets the deadline to `now + 5 s` (capped at 60 extensions), so the clock only stops when nobody
> answers — the snipe becomes the game instead of the exploit.
>
> When the hammer falls, settlement happens in the rollup: the lot goes to the winner, the escrow to the
> seller, and nobody takes a fee. The validator then commits the final state to Solana and **hands the
> account back to the program through the delegation program's callback**, so the winner owns the lot on
> the base layer, with the program as the account owner again.
>
> ### Why this needs an Ephemeral Rollup
> The mechanic is a latency game. With 400 ms slots and a fee per bid, a bidding war is a fee war and the
> "last call" rule is unaffordable. With ~10 ms and zero fees, a fan can answer a snipe for free, and six
> bids in the closing window are six free transactions rather than six blocks of gas.
>
> ### MagicBlock integration (not a mock)
> - delegation, scheduled commit, and `CommitAndUndelegate` are built from the published wire formats
>   (no SDK), against the public devnet validator `MAS1Dt9q…`;
> - the delegation program's undelegation callback (`[196, 28, 41, 206, 48, 37, 51, 167]`) is implemented
>   and verified: the base-layer transaction logs `undelegated … back to this program`, and the account
>   owner is the program again;
> - the failing pre-fix transaction is on chain too, so the integration is verifiable rather than claimed.
>
> ### What is live
> Program `ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7`, auction #401: 10 rollup transactions (6 of them
> last-call snipes), settlement, commit + undelegate, winner owns the lot on Solana.

**Website** — https://simsue-labs.github.io/lastcall/
(browser replay of the recorded auction, plus a live read of the lot account from devnet)

**GitHub repo (public)** — https://github.com/simsue-labs/lastcall (MIT)

**Pitch & demo video** — https://simsue-labs.github.io/lastcall/lastcall-demo.mp4 (92 s, 1080p; also embedded on the site)

**Explorer link (integration proof)** —
https://explorer.solana.com/tx/CUjNh6wRzMDbKW3rx23NhSNow1MH8VBU2TCdXp1VXgpUqfQ1bR3VENEgzMZfgeXi9SuAe8GgksKRrLHoYB2hkS1?cluster=devnet
(the base-layer transaction that commits the settled auction and runs the undelegation callback)

**On-chain addresses**
- program: `ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7`
- lot account (auction #401): `DtPP9nL9YGm2CKb6CYjDTzmK7QCqRMqG5ThSXgsKDnTt`
- deploy tx: `258GnRWCMN5LRbXzX4Eekf2WXiG7qPvzTWT55iX1icQKk56VnFtw7bFKJA3xraP1Vyhn9WHCf9W5PhQYTsmfrSGP`
- upgrade tx (undelegate callback): `48nHfPVxGGP9GhrAqb73B6i5epbqPFs1kedPvQH6uYG541rUWTxDQyzhfqFJzM4TPmzZ5c66KMf1wDhkRdtCq4RT`
- rollup: `devnet-as.magicblock.app`, validator `MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57`

**Team** — one builder, no team members to list.

**Prize category** — main prize pool (1st $500 / 2nd $250 / 3rd $150, USDC) — no side track claimed.

## Payout

Prizes are paid in USDC. The payout address is given at award time; funds are moved to the user's
MetaMask wallet on BNB Chain (`0x58413C1546d3dac727B8f8BFE4B7BB260ae7aB65`) after receipt — i.e. the
Solana USDC is bridged/swapped to BNB Chain USDC and sent on, not left on Solana.

## Pre-submission checklist

- [x] public GitHub repo, MIT, README with protocol + quickstart
- [x] program deployed on devnet and callable by anyone
- [x] ER integration proven on chain (delegation, bids, settle, commit, undelegate handback)
- [x] replay page live and readable in a browser
- [x] demo video produced and published (92 s, `lastcall-demo.mp4` on the site)
- [ ] submission form filled within the 12-15 19:00 ~ 12-22 19:00 KST window
- [ ] 0tx.io lease alive through judging (expires 2026-12-17 → extend by 30 days, free)

## Judging notes (what to look at, in order)

1. `EVIDENCE.md` §2–3: the ten rollup transactions and the base handback, with full signatures.
2. The failing pre-fix base tx `7yCAx8N1Zm2jr7K43gxDHBwvgEyaoPnZXncJPyEsnk6MtVphQi5CwXmgaGBqKpfXSWE2cbqvTtSbUyWiaYhAKLk`
   (`InstructionError: InvalidInstructionData` at instruction 1) — proof that the callback is real.
3. `lib.rs`, the undelegation callback at the end of the instruction set.
4. `index.html`, the replay.
