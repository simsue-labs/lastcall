// Read a lot back from Solana and print what the chain says — owner, state, and the base-layer
// transactions that touched it, including the undelegation callback log.
//
//   node client/verify.mjs 401
import { Connection } from '@solana/web3.js';
import { PROGRAM_ID, itemPda, readItem } from './lastcall.mjs';

const BASE = new Connection(process.env.BASE_RPC || 'https://api.devnet.solana.com', { commitment: 'confirmed' });
const seq = Number(process.argv[2] || 401);
const pda = itemPda(seq);

const info = await BASE.getAccountInfo(pda);
if (!info) {
  console.log(`lot #${seq} ${pda.toBase58()} not found on Solana`);
  process.exit(1);
}
const item = await readItem(BASE, seq);
console.log(`lot #${seq}`);
console.log(`  account        ${pda.toBase58()}`);
console.log(`  account owner  ${info.owner.toBase58()}${info.owner.equals(PROGRAM_ID) ? '  <- this program (undelegated)' : ''}`);
console.log(`  owner (state)  ${item.owner.toBase58()}`);
console.log(`  settled        ${item.settled}`);
console.log(`  high bid       ${(item.highBid / 1e9).toFixed(4)} SOL`);
console.log(`  bids           ${item.bids}`);
console.log(`  extensions     ${item.extensions}`);

console.log('\nbase transactions touching the account:');
for (const s of await BASE.getSignaturesForAddress(pda, { limit: 6 })) {
  console.log(`  ${s.slot}  ${s.err ? 'FAILED ' + JSON.stringify(s.err) : 'ok'}  ${s.signature}`);
  const tx = await BASE.getTransaction(s.signature, { maxSupportedTransactionVersion: 1, commitment: 'confirmed' });
  for (const log of (tx?.meta?.logMessages || [])) {
    if (/undelegat|failed/.test(log)) console.log(`        ${log}`);
  }
}
