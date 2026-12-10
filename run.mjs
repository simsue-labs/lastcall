// Two-phase demo driver for LastCall.
//
//   node run.mjs battle --seq 101 --duration 40     open a lot, delegate it, fight over it in the rollup
//   node run.mjs close  --seq 101                   settle, undelegate to Solana, verify, cash out
//
// The split exists because a clean run takes longer than one command window: the rollup keeps its
// own clock, so close() waits for it to pass the deadline before settling.
import fs from 'node:fs';
import path from 'node:path';
import { Connection, Keypair, PublicKey, SystemProgram, Transaction, sendAndConfirmTransaction } from '@solana/web3.js';
import {
  BASE_RPC,
  ER_RPC,
  KIND_ITEM,
  KIND_STAKE,
  PROGRAM_ID,
  bidIx2,
  commitIx2,
  delegateIx2,
  itemPda,
  listIx,
  loadKey,
  readItem,
  readStake,
  saveKey,
  send,
  settleIx2,
  sleep,
  stakeInitIx,
  stakePda,
  stakeTopUpIx,
  stakeWithdrawIx,
  waitFor,
} from './lastcall.mjs';

const BASE = new Connection(BASE_RPC, { commitment: 'confirmed' });
const ER = new Connection(ER_RPC, { commitment: 'confirmed' });
const DELEGATION_PROGRAM = new PublicKey('DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh');
const HERE = path.dirname(new URL(import.meta.url).pathname);
const STATE = path.join(HERE, '..', 'demo-state.json');

const lamports = (n) => `${(Number(n) / 1e9).toFixed(6)} SOL`;
const log = (...a) => console.log(...a);

function flags() {
  const out = {};
  const rest = process.argv.slice(3);
  for (let i = 0; i < rest.length; i += 1) {
    if (!rest[i].startsWith('--')) continue;
    const key = rest[i].slice(2);
    const next = rest[i + 1];
    if (next === undefined || next.startsWith('--')) out[key] = true;
    else {
      out[key] = next;
      i += 1;
    }
  }
  return out;
}

function ensureKey(name) {
  const file = path.join(HERE, '..', 'keys', `${name}.json`);
  if (fs.existsSync(file)) return loadKey(name);
  const kp = name === 'seller' ? Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync('/workspace/work/blitz_v11/id.json', 'utf8')))) : Keypair.generate();
  saveKey(name, kp);
  log(`generated ${name}: ${kp.publicKey.toBase58()}`);
  return kp;
}

async function delegatedInfo(target) {
  const info = await BASE.getAccountInfo(target, 'confirmed');
  if (!info) return { exists: false, delegated: false };
  return { exists: true, delegated: info.owner.equals(DELEGATION_PROGRAM) };
}

async function ensureStake(kp, credit) {
  const stake = stakePda(kp.publicKey);
  const { exists, delegated } = await delegatedInfo(stake);
  if (!exists) {
    const sig = await send(BASE, [stakeInitIx({ owner: kp.publicKey, amount: credit })], [kp]);
    log(`stake init ${kp.publicKey.toBase58().slice(0, 8)}… ${lamports(credit)} ${sig.slice(0, 16)}…`);
  }
  const after = await delegatedInfo(stake);
  if (!after.delegated) {
    const sig = await send(BASE, [delegateIx2({ payer: kp.publicKey, kind: KIND_STAKE, target: stake })], [kp], { cu: 400_000 });
    log(`delegate stake ${kp.publicKey.toBase58().slice(0, 8)}… ${sig.slice(0, 16)}…`);
  }
  const landed = await waitFor(async () => (await ER.getAccountInfo(stake, 'confirmed')) ? true : null, { timeoutMs: 45_000, everyMs: 2_000 });
  log(`stake ${kp.publicKey.toBase58().slice(0, 8)}… live in rollup: ${Boolean(landed)}`);
}

async function battle() {
  const f = flags();
  const seq = Number(f.seq || 101);
  const duration = Number(f.duration || 40);
  const sellerName = f.seller || 'seller';
  const cName = f.b1 || 'bidderC';
  const dName = f.b2 || 'bidderD';
  const seller = ensureKey(sellerName);
  const c = ensureKey(cName);
  const d = ensureKey(dName);

  log(`\n== LastCall battle · program ${PROGRAM_ID.toBase58()} · lot #${seq}`);
  log(`base ${BASE_RPC}\nER   ${ER_RPC}\n`);

  // New bidders get their own wallet float so the demo starts from a clean balance.
  for (const kp of [c, d]) {
    const balance = await BASE.getBalance(kp.publicKey);
    if (balance < 10_000_000) {
      const tx = new Transaction().add(
        SystemProgram.transfer({ fromPubkey: seller.publicKey, toPubkey: kp.publicKey, lamports: 10_000_000 - balance })
      );
      const sig = await sendAndConfirmTransaction(BASE, tx, [seller], { commitment: 'confirmed' });
      log(`funded ${kp.publicKey.toBase58().slice(0, 8)}… ${sig.slice(0, 16)}…`);
    }
    await ensureStake(kp, 4_000_000);
  }
  await ensureStake(seller, 1_000_000);

  const listSig = await send(
    BASE,
    [
      listIx({
        seller: seller.publicKey,
        seq,
        title: f.title || 'Blade Runner · 35mm opening night stub',
        reserve: 1_000_000,
        durationSecs: duration,
        minIncrement: 200_000,
      }),
    ],
    [seller]
  );
  log(`listed #${seq} for ${duration}s ${listSig.slice(0, 20)}…`);

  const { delegated } = await delegatedInfo(itemPda(seq));
  if (!delegated) {
    const sig = await send(BASE, [delegateIx2({ payer: seller.publicKey, kind: KIND_ITEM, target: itemPda(seq) })], [seller], { cu: 400_000 });
    log(`delegate lot ${sig.slice(0, 20)}…`);
  }
  const live = await waitFor(async () => (await ER.getAccountInfo(itemPda(seq), 'confirmed')) ? true : null, { timeoutMs: 60_000, everyMs: 2_000 });
  log(`lot live in rollup: ${Boolean(live)}`);
  if (!live) throw new Error('lot did not reach the rollup');

  const t0 = Date.now();
  let item = await readItem(ER, seq);
  log(`opening price ${lamports(item.reserve)} · market ${new Date(item.endsAt * 1000).toISOString()}`);

  const war = [
    [c, 1_000_000],
    [d, 1_200_000],
    [c, 1_400_000],
    [d, 1_600_000],
  ];
  let previous = null;
  const txs = [];
  for (const [kp, amount] of war) {
    const sig = await send(ER, [bidIx2({ bidder: kp.publicKey, seq, amount, previousBidder: previous })], [kp], { cu: 200_000 });
    txs.push(sig);
    item = await readItem(ER, seq);
    log(`bid ${lamports(amount)} by ${kp.publicKey.toBase58().slice(0, 6)}… → high ${lamports(item.highBid)} · ${sig.slice(0, 20)}…`);
    previous = kp.publicKey;
    await sleep(300);
  }

  // Last-call war: keep answering until the rollup clock closes the lot. Each bid inside the
  // closing window pushes the deadline forward, so this loop is the game itself.
  let snipes = 0;
  for (let attempt = 0; attempt < 20; attempt += 1) {
    const current = await readItem(ER, seq);
    if (!current || !current.isLive) break;
    const secondsLeft = current.endsAt - Math.floor(Date.now() / 1000);
    if (secondsLeft > 3) {
      await sleep(Math.min(2_000, Math.max(300, (secondsLeft - 3) * 400)));
      continue;
    }
    const kp = snipes % 2 === 0 ? c : d;
    if (kp.publicKey.equals(current.highBidder)) {
      await sleep(400);
      continue;
    }
    const amount = current.highBid + current.minIncrement;
    try {
      const sig = await send(ER, [bidIx2({ bidder: kp.publicKey, seq, amount, previousBidder: current.highBidder })], [kp], { cu: 200_000 });
      txs.push(sig);
      snipes += 1;
      item = await readItem(ER, seq);
      log(`snipe ${lamports(amount)} by ${kp.publicKey.toBase58().slice(0, 6)}… → clock ${new Date(item.endsAt * 1000).toISOString()} (extensions ${item.extensions}) · ${sig.slice(0, 16)}…`);
    } catch (err) {
      if (String(err.message).includes('lot is closed') || String(err.message).includes('0x0')) break;
      throw err;
    }
  }

  const elapsed = (Date.now() - t0) / 1000;
  log(`\n${txs.length} rollup transactions in ${elapsed.toFixed(1)}s — clock now ${new Date(item.endsAt * 1000).toISOString()}`);
  fs.writeFileSync(STATE, JSON.stringify({
    seq,
    seller: sellerName,
    bidders: [cName, dName],
    bids: txs,
    highBid: item.highBid,
    highBidder: item.highBidder.toBase58(),
    endsAt: item.endsAt,
  }, null, 2));
}

async function waitForBaseOwner(target) {
  return waitFor(async () => {
    const info = await BASE.getAccountInfo(target, 'confirmed');
    return info && info.owner.equals(PROGRAM_ID) ? info : null;
  }, { timeoutMs: 120_000, everyMs: 3_000 });
}

async function close() {
  const f = flags();
  const state = JSON.parse(fs.readFileSync(STATE, 'utf8'));
  const seq = Number(f.seq || state.seq);
  const seller = ensureKey(state.seller || 'seller');
  const [cName, dName] = state.bidders || ['bidderC', 'bidderD'];
  const winner = state.highBidder === loadKey(cName).publicKey.toBase58() ? loadKey(cName) : loadKey(dName);

  log(`\n== LastCall close · lot #${seq} · winner ${winner.publicKey.toBase58()}`);

  let item = await readItem(ER, seq);
  log(`rollup state: high ${lamports(item.highBid)} by ${item.highBidder.toBase58().slice(0, 8)}… · settled ${item.settled}`);

  if (!item.settled) {
    let sig = null;
    for (let attempt = 0; attempt < 20 && !sig; attempt += 1) {
      try {
        sig = await send(ER, [settleIx2({ caller: seller.publicKey, seq, seller: seller.publicKey, winner: winner.publicKey })], [seller], { cu: 200_000 });
      } catch (err) {
        if (!String(err.message).includes('auction runs until')) throw err;
        await sleep(3_000);
      }
    }
    if (!sig) throw new Error('settle never became possible');
    item = await readItem(ER, seq);
    log(`settled in rollup → owner ${item.owner.toBase58()} for ${lamports(item.highBid)} (${sig.slice(0, 20)}…)`);
  }

  for (const [kind, target, payer] of [
    [KIND_ITEM, itemPda(seq), seller],
    [KIND_STAKE, stakePda(winner.publicKey), winner],
    [KIND_STAKE, stakePda(seller.publicKey), seller],
  ]) {
    const sig = await send(ER, [commitIx2({ payer: payer.publicKey, kind, target, undelegate: true })], [payer], { cu: 400_000 });
    log(`commit + undelegate ${kind === KIND_ITEM ? 'lot' : 'stake'} ${sig.slice(0, 20)}…`);
  }

  const landed = await waitForBaseOwner(itemPda(seq));
  if (!landed) throw new Error('lot did not return to Solana');
  const base = await readItem(BASE, seq);
  log(`\nON SOLANA: lot #${seq} settled=${base.settled} owner=${base.owner.toBase58()} price=${lamports(base.highBid)}`);

  const sellerStake = await waitFor(async () => {
    const info = await BASE.getAccountInfo(stakePda(seller.publicKey), 'confirmed');
    return info && info.owner.equals(PROGRAM_ID) ? await readStake(BASE, seller.publicKey) : null;
  }, { timeoutMs: 120_000, everyMs: 3_000 });
  if (sellerStake) {
    log(`seller rollup balance on Solana: ${lamports(sellerStake.total)}`);
    if (sellerStake.total > 0) {
      const sig = await send(BASE, [stakeWithdrawIx({ owner: seller.publicKey, amount: sellerStake.total })], [seller]);
      log(`seller cashed out ${lamports(sellerStake.total)} to the wallet ${sig.slice(0, 20)}…`);
    }
  }

  const report = {
    programId: PROGRAM_ID.toBase58(),
    seq,
    winner: winner.publicKey.toBase58(),
    price: base.highBid,
    bids: state.bids,
    settledOnSolana: base.settled,
  };
  fs.writeFileSync(path.join(HERE, '..', 'demo-run.json'), JSON.stringify(report, null, 2));
  log('\nwrote demo-run.json');
}

const cmd = process.argv[2];
const run = { battle, close }[cmd];
if (!run) {
  console.error('usage: node run.mjs battle|close [--seq N] [--duration S]');
  process.exit(1);
}
run().catch((err) => {
  console.error('FAILED:', err.message || err);
  if (err.logs) console.error(err.logs.join('\n'));
  process.exit(1);
});
