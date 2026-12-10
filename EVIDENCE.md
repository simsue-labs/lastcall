# Evidence — LastCall on Solana devnet

Everything below was produced on 2026-12-10 (KST) by running the client in this repository against
`https://api.devnet.solana.com` and the public rollup `https://devnet-as.magicblock.app`
(identity `MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57`).

## 1. Program

| | |
|---|---|
| program id | `ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7` |
| deploy tx | `258GnRWCMN5LRbXzX4Eekf2WXiG7qPvzTWT55iX1icQKk56VnFtw7bFKJA3xraP1Vyhn9WHCf9W5PhQYTsmfrSGP` |
| binary | sBPF v3, 113,104 bytes |
| explorer | https://explorer.solana.com/address/ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7?cluster=devnet |

Deployment used a leased devnet program account (`0tx.io/draft`): the ID is reserved, the `.so` is
uploaded, and the deploy is paid for by the lease. No mainnet payment was involved.

## 2. One auction, end to end (lot #202)

Lot: `Blade Runner · 35mm opening night stub`, reserve 0.001 SOL, increment 0.0002 SOL, 40 s.
Bidders: `FTDTYzPG…` and `9LaYa4A7…`, each with a delegated `Stake` account.

Rollup transactions (all zero-fee, all inside the Ephemeral Rollup):

| # | what | signature |
|---|---|---|
| 1 | bid 0.0010 | `33yhUjngPqHwJFnHFJ8iypZvgvWuwUGjB2ctSQGiKpGB76PituQFteUVLLDPprxVnzrVn4wfgXp7jjdWmr8hDWXk` |
| 2 | bid 0.0012 (refund #1) | `23Q2EZo8ppSAP9MwM3y5NvwDc3m39nE7S3mXPdCMg6MSBjehJzD4t7Pugsr7UdYBEfKJGoabLUxyUfDJEha7EeL5` |
| 3 | bid 0.0014 (refund #2) | `5YeGPQGuTeeV4KFQ3gCqYMLZiVcfcRocb49E3bVq9bLWc35JwC43ychFuykJVVZnWNDLMgK33jrm154YnS8zqKrs` |
| 4 | bid 0.0016 (refund #3) | `4c8cm5wKrpPaxuGRJgZH9WDa7qMR6FZeXMBbEk3vnrpK72w6qrLj24sZ6TYu6PeC8BbVQSrYiq9ugawULhEB7em` |
| 5 | **snipe 0.0018 → +1 extension** | `2shhA28z7p65dv32p5av6j6LQ3L7jvUfL6H4y5FwTPe35Y6TSnwjSH41K6pxxEEJQW581SCzcR1gRnXaZQ6RZtx5` |
| 6 | **snipe 0.0020 → +2 extensions** | `5Z6uXCXUAqWGz1RG7SMUixsYwosX141u2bxLmbgDUPuAbKvURU9h6ja6iEfxvT3zWfQjT7YMkxqwVeWZmnKFC4Lu` |

Settlement inside the rollup: `9i4mT28qXVPqYbe4w3zP…` (owner → `9LaYa4A7…`, price 0.0020 SOL, no fee).
The whole war took 39.4 s, six transactions, 0 fees.

## 3. The result is on Solana

After `CommitAndUndelegate`, the lot account on the **base layer** decodes to:

```
#202 owner=9LaYa4A7 high=2000000 by=9LaYa4A7 settled=true bids=6 ext=2 acctOwner=DELeGGvX
```

That is the rollup's state — six bids, two last-call extensions, the winner as owner — written to
Solana. Verify it yourself:

```bash
solana account <lot pda> -u https://api.devnet.solana.com --output json
```

The lot PDA for `seq = 202` under this program is derived as
`findProgramAddress(["item", u64le(202)], ADYZw2VQS5kSHeye83o7s8Cw162ABRixcSHonW5PfRx7)`; the client
prints it in `battle`.

**Known limit.** The account's *owner* is still the delegation program (`DELeGGvX…`), not
`ADYZw2VQ…`: the state commit landed, the ownership handback from `CommitAndUndelegate` is still
pending on the public devnet validator.

## 4. Building in this environment (reproducible notes)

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

## 5. Tests

`cargo test` — 10 tests, all passing:

- wire format round-trips for `Item` and `Stake`, and instruction decoding;
- reserve / increment ladder;
- a bid outside the window leaves the clock alone;
- a bid inside the window extends it, and a second snipe extends it again;
- extensions stop at the cap;
- liveness follows the clock.
