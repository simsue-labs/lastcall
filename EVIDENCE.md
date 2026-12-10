# Evidence — LastCall on Solana devnet

Everything below was produced on 2026-12-10/11 (KST) by running the client in this repository against
`https://api.devnet.solana.com` and the public rollup `https://devnet-as.magicblock.app`
(identity `MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57`).

The final run is **auction #401**: a 30-second lot, ten rollup transactions, six last-call
extensions, settlement, and a **clean handback of account ownership to the program** — the last
open defect from the first run is closed (section 4).

## 1. Program

| | |
|---|---|
| program id | `ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7` |
| first deploy tx | [`258GnRWC…frSGP`](https://explorer.solana.com/tx/258GnRWCMN5LRbXzX4Eekf2WXiG7qPvzTWT55iX1icQKk56VnFtw7bFKJA3xraP1Vyhn9WHCf9W5PhQYTsmfrSGP?cluster=devnet) (sBPF v3, 113,104 B) |
| upgrade tx (undelegate callback) | [`48nHfPVx…Cq4RT`](https://explorer.solana.com/tx/48nHfPVxGGP9GhrAqb73B6i5epbqPFs1kedPvQH6uYG541rUWTxDQyzhfqFJzM4TPmzZ5c66KMf1wDhkRdtCq4RT?cluster=devnet) (120,240 B code, 131,120 B program data) |
| explorer | https://explorer.solana.com/address/ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7?cluster=devnet |
| rollup | `devnet-as.magicblock.app`, validator `MAS1Dt9q…` |

Deployment used a leased devnet program account (`0tx.io/draft`, lease `drf_3f2e9e9eca44e42a`): the ID
is reserved, the `.so` is uploaded, and the lease pays the rent. No mainnet payment was involved.

Note on the upgrade: Solana's loader refuses an in-place `ExtendProgram` that grows the program data by
less than 10,240 bytes (`ExtendProgram requires a minimum of 10240 additional bytes`). The fixed
program is only 7,136 bytes larger than the first deployment, so the binary is uploaded with zero
padding to a 131,120-byte file (bytes after the ELF are never executed) and the loader accepts the
extension. `target/deploy/lastcall.so` is the unpadded build.

## 2. One auction, end to end (lot #401)

Lot: `Blade Runner · 35mm opening night stub`, reserve 0.001 SOL, increment 0.0002 SOL, 30 s.
Seller `GcaMx4CR…` (`sellerB` in the client), bidders `FH6gqEi3…` and `6xB7oUpi…`, each with a
delegated `Stake` account.

Lot PDA: `DtPP9nL9YGm2CKb6CYjDTzmK7QCqRMqG5ThSXgsKDnTt`
(`findProgramAddress(["item", u64le(401)], ADYZw2VQ…)`).

Rollup transactions — all zero-fee, all inside the Ephemeral Rollup (`ER` slot 1294057737–1294061962):

| # | what | signature |
|---|---|---|
| 0 | list the lot on Solana, then delegate it | `484FggpZzNQPKzQhRQfpodVRB8gvAiiFRtEuScmQKWXzLHS2gtCJRfVi8UXbNLT7cnueYXUb3pTjymLwA7shy5uq` |
| 1 | bid 0.0010 | `2CSUoQfKPizicTGQgnhUrQM9QzXgf4F6zCRxjW6ZjpRN2eFCYTmCs1qcBXksWP28CzisW8GNXDaXRjX2Fx5xC9a9` |
| 2 | bid 0.0012 (refund #1) | `3mubBiWYfuMgYwhQrpFXDQLnnjjJq49dK8HA6ah4kfPNqU8t4r99vyeernZVpAEX5AnFJmphwF41AjfzMeg8nrmR` |
| 3 | bid 0.0014 (refund #2) | `AKzFqDvrNnEQu5gs3nP5ed44wwcUv8VPnD5wHp74CkTqXRDmb39rj4K43E7kXfaEu9bqYSbXhzGXkBk8Vnys34X` |
| 4 | bid 0.0016 (refund #3) | `64RsGdryQZGzLiftTPLUpybScA7phjRrLUH8Yx6TzrwJ8MGLX9v7o8UaYUo6DCVpZJB7uSpnQ89SRWQ6GeQfwsmL` |
| 5 | **snipe 0.0018 → +1 extension** | `5PJkinWmgd1W7pqmjjrfpEEskKvr6so94unEqrDrZUsFRcYveqLnpjQHe7hb7ffMY2rqCmtWAXi4bmkFW8n3CkHd` |
| 6 | **snipe 0.0020 → +2** | `5PdenXkLfK72e46iSoe36JVZuGRTSLy5ayS68eTywUtfzF7SAuXsFKaFsJksGXTCP5EK2eMZQD8GJR1eq4J7K9s6` |
| 7 | **snipe 0.0022 → +3** | `4HQpurDvr7CF7RvsX82o9kLqWAaHvFbXP6BrBmLjasVCL9r6dXciTi6YqiDKCb5wcaXEJxuhPZx3AudPy8gWi3iW` |
| 8 | **snipe 0.0024 → +4** | `5af2sFeeY2Gifazuk2AHQ7MFYmSC286KUQpgJxg1yzv4wkmRFDZW2pTLZxG1WG4cmzedL2okBGWu2XCj5WhpL6rR` |
| 9 | **snipe 0.0026 → +5** | `5UwTTGKurh5Vwzdo4sfWMud9xgD4ayKeW466vGcuJmjozSAbgCy167qqqnXfo7K1w2KnvwUKq9i54ZwLkjrBJUUr` |
| 10 | **snipe 0.0028 → +6** | `4Rs8t4jvCi1LiPGK5gsbyMcrbGyQi4CeJUqfqfP4nW4cPJVoFK9iSSwUL2443MiVx8Hw9NhzsdofrzBX9B2DH6cD` |
| 11 | settle (winner `6xB7oUpi…`, 0.0028 SOL, no fee) | `3bobf2renJgoeRUZ41nWxa4vrVC3TmmQZRNCWA9MqEbU7RPsvB8yA3dP1K3VTbLmLM3BkE2qiRAvpBMpYt7DiCL5` |
| 12 | commit + undelegate (lot) | `4H2tCfodnskpm8JWqMyPMCKYtTPXZGzFHf9xpJATuzR5ewAW4ukVpmefHwa1BZJamfHuHB9FQEmT8SyxBHn6yetF` |

The war: 10 bids in 35.4 s, six of them inside the 5-second closing window, each pushing the deadline
forward 5 s — the clock only stopped because nobody answered. Fees paid inside the rollup: **0**.

## 3. The result is on Solana

Base-layer transaction for the lot PDA:
[`CUjNh6wR…hkS1`](https://explorer.solana.com/tx/CUjNh6wRzMDbKW3rx23NhSNow1MH8VBU2TCdXp1VXgpUqfQ1bR3VENEgzMZfgeXi9SuAe8GgksKRrLHoYB2hkS1?cluster=devnet)
(slot 531589691). It carries the commit followed by the delegation program's `Undelegate`, which CPIs
into this program — and the program's callback logs:

```
Program log: undelegated DtPP9nL9YGm2CKb6CYjDTzmK7QCqRMqG5ThSXgsKDnTt back to this program (180 bytes)
```

Reading the account back from Solana:

```
lot #401  owner=6xB7oUpi9h1E1kjpny4yBdhUJxnYa3soPd64BTTXH7UC  settled=true  price=0.0028 SOL
          account owner = ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7
```

The winner's stake (`AMrDhds1…`, handback tx `2aztNYH8…`) and the seller's stake (`8WQUio1…`,
handback tx `3R3HpZgk…`) came back the same way, and the seller then withdrew the proceeds
(`5hBWCch2Y7fYAj8DeRbfZdW84zFd9SdV9m9Kc49BJyHvPFxFuaCoPdkESkAxGhJN6p3FPxni9iitDGjH9wz8K5Tu`,
0.0038 SOL) with a plain instruction on the base layer — which only works if the program owns the
account again.

Verify it yourself (any of these):

```bash
# the lot, as Solana sees it
solana account DtPP9nL9YGm2CKb6CYjDTzmK7QCqRMqG5ThSXgsKDnTt -u https://api.devnet.solana.com --output json
# the base transaction, with the undelegate callback log
solana confirm -v CUjNh6wRzMDbKW3rx23NhSNow1MH8VBU2TCdXp1VXgpUqfQ1bR3VENEgzMZfgeXi9SuAe8GgksKRrLHoYB2hkS1 -u https://api.devnet.solana.com
```

## 4. The undelegation handback — what was wrong and what fixed it

The first run (auction #202) showed the exact failure that most ER integrations ship with: the state
committed to Solana correctly, but the account owner stayed `DELeGGvX…` because the delegation program's
`Undelegate` ends with a CPI back into the owner program and **the owner program has to answer it**. Our
program did not have that entry point, so the base transaction failed with
`InstructionError::InvalidInstructionData` at instruction 1 — provable, because the base transaction
`7yCAx8N1…` (slot 531579496) is on chain with that error.

The fix is the documented callback contract, implemented in `lib.rs`:

- discriminator `[196, 28, 41, 206, 48, 37, 51, 167]` followed by `borsh(Vec<Vec<u8>>)` — the seeds the
  account was delegated with;
- accounts `[delegated_account (writable), undelegate_buffer (writable, signer), payer (writable,
  signer), system_program]`;
- the handler refuses anything that is not the canonical `undelegate-buffer` PDA of that very account
  (`["undelegate-buffer", account]` under the delegation program), refuses seeds that do not rebuild the
  account, then re-creates the PDA with rent from the delegation record, copies the committed bytes into
  it and assigns it back to this program. The delegation program checks afterwards that what we wrote is
  byte-identical to what it committed, then closes the buffer.

Two proofs on chain:

1. **a stuck account recovered.** Stake `CXrXrHrC…` (bidder C) was left delegated by the pre-fix run. Sending
   `CommitAndUndelegate` again from the rollup
   (`2zcz9EG89oNVs645CqTi7RXohn7gqUnLYLTTQ7psweHudaUFsbtFikf6co9rbMswac3LBpqt1WLVYqQQNomwg8YF`)
   ended with the owner back at `ADYZw2VQ…` and the stake still holding its 0.0024326 SOL.
2. **every fresh run now closes cleanly** — section 3: lot, winner stake and seller stake all returned,
   and the seller's withdrawal on the base layer succeeded.

`cargo test` covers the callback wire format (discriminator recognition, seed parsing, truncated payload
rejection) alongside the auction rules: **12 tests**.

## 5. Building in this environment (reproducible notes)

The SBF toolchain needed three fixes that are easy to hit in a container:

1. **No host C linker** for the crates that `cargo build-sbf` compiles for the host (build scripts and
   proc-macros). Zig works: `zig 0.13.0`, pointed at by `~/.cargo/config.toml`:
   ```toml
   [target.x86_64-unknown-linux-gnu]
   linker = "/workspace/work/tools/zigcc.sh"
   ```
2. **`cargo-build-sbf` exports `CC=<platform-tools>/clang`**, and `zig cc` then fails with
   `LibCStdLibHeaderNotFound`. The wrapper clears it:
   ```sh
   #!/bin/sh
   unset CC CXX LD AR
   export ZIG_GLOBAL_CACHE_DIR=/workspace/work/tools/zigcache
   export ZIG_LOCAL_CACHE_DIR=/workspace/work/tools/zigcache
   exec /workspace/work/tools/zig-linux-x86_64-0.13.0/zig cc "$@"
   ```
3. **`~/.cache/zig` is not durable here**; keeping the zig cache inside the workspace avoids an
   invalidated cache between runs.

Program build: `cargo build-sbf --arch v3` → `target/deploy/lastcall.so`.

## 6. Reproduce it

```bash
npm install
node run.mjs battle --seq 500 --duration 30        # list, delegate, zero-fee bidding war
node run.mjs close  --seq 500                      # settle, commit+undelegate, read back from Solana
```

Both commands print every transaction, and `close` ends by reading the lot from Solana and checking the
account owner is the program.

## 7. Second run, same program (reproducibility)

Auction **#501** was run later the same night with fresh wallets, to show the flow is repeatable and not a
one-off state:

| | |
|---|---|
| lot | `9wM7Zt9UVRJsKbAKCuUjfsCb58oKfBcqB52fcsj45LSz` |
| rollup | 10 transactions (4 bids + 6 last-call snipes), 6 extensions, **0 fees** |
| settle | `5AJv9wzS5JTFPPoHpv1y…` inside the rollup, 0.0028 SOL, no fee |
| handback tx | `1227TkqqctxWqzoZNR2gtfpU4GgTC82ViYmDBdxo3sQf6K8WjEHqTFrEhzAi3Wm8u8k38tHV36Wor6v1pN8YdLHK` |
| its log | `undelegated 9wM7Zt9U… back to this program (180 bytes)` |
| result on Solana | `settled=true`, owner `134AYXtd…`, account owner `ADYZw2VQ…` |
| cash out | seller withdrew 0.0038 SOL on the base layer, `5n555sk2…` |

`node verify.mjs 501` reprints all of it from the chain.
