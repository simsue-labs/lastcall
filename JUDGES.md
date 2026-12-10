# For judges — claims, and where each one is proven

Every claim this project makes is checkable on devnet or in this repository. This page maps them.

## 1. "It uses a MagicBlock Ephemeral Rollup for real."

| Claim | Proof |
|---|---|
| the lot is delegated into the rollup | base txs `3btX6raq…` (list) and `mvDpcnyA…` (delegate) for lot #401 |
| bids execute inside the rollup, not on Solana | the ten bid/snipe signatures are rollup transactions, listed in `EVIDENCE.md` §2; a base-layer search for the lot shows no bid transaction |
| fees inside the rollup are zero | every rollup transaction has `meta.fee = 0` (query any signature against `devnet-as.magicblock.app`) |
| the final state is committed back to Solana | base tx `CUjNh6wR…hkS1` writes `settled=true`, winner, 10 bids, 6 extensions into the lot account |
| the account is handed back to the program | same transaction logs `undelegated DtPP9nL9… back to this program (180 bytes)`; the account owner is `ADYZw2VQ…` again |

## 2. "The undelegation callback is implemented correctly."

The delegation program calls the owner program with discriminator `[196, 28, 41, 206, 48, 37, 51, 167]`
and `borsh(Vec<Vec<u8>>)` seeds. `lib.rs` (`process_undelegate_callback`) verifies the canonical
`undelegate-buffer` PDA and the seeds, re-creates the PDA with rent from the delegation record, copies the
committed bytes and assigns the account back.

- the callback parses correctly: `cargo test` (`the_delegation_callback_is_recognised_by_its_discriminator`,
  `a_truncated_callback_payload_is_rejected`)
- it really runs on chain: `EVIDENCE.md` §3 (log line) and §4 (a stuck account from the pre-fix run that the
  fix recovered, tx `2zcz9EG8…`)
- the pre-fix failure is on chain too, so the fix is not a story: base tx
  `7yCAx8N1Zm2jr7K43gxDHBwvgEyaoPnZXncJPyEsnk6MtVphQi5CwXmgaGBqKpfXSWE2cbqvTtSbUyWiaYhAKLk`
  failed with `InstructionError: InvalidInstructionData` at instruction 1 — the unanswered callback.

## 3. "The auction rules are what the README says."

`cargo test` covers the wire format, the reserve/increment ladder, the last-call extension inside the
5-second window, the extension cap, liveness, and the callback payload: 14 tests, no network needed.

## 4. "Anyone can run it."

```bash
git clone https://github.com/simsue-labs/lastcall && cd lastcall
npm install
node run.mjs battle --seq 900 --duration 30    # needs a funded devnet keypair in keys/
node run.mjs close  --seq 900
node verify.mjs 900
```

`verify.mjs` prints the account owner, the seeded state, and every base-layer transaction with the
callback log. The program id is live until 2026-12-24 at least (the devnet lease is extended past judging).

## 5. What is *not* claimed

- The rollup validator is the public devnet one; nothing here runs our own validator.
- Bids are placed by the client in `run.mjs` (three keypairs), not by a hosted backend. There is no
  front-end that signs rollup transactions from a browser wallet — the site replays a recorded run and
  reads the lot live.
- No mainnet deployment.
