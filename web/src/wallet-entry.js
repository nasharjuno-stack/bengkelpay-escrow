// Titik masuk bundel browser: Soroban SDK + Freighter, dibundel esbuild ke web/vendor/wallet.js.
// Dibuat oleh: npm --prefix web run build:wallet (lihat web/package.json).
import {
  Address,
  Asset,
  Contract,
  Keypair,
  Networks,
  StrKey,
  TransactionBuilder,
  Account,
  Operation,
  contract,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";
import {
  isConnected,
  requestAccess,
  getAddress,
  getNetworkDetails,
  signTransaction,
  signAuthEntry,
} from "@stellar/freighter-api";

window.BengkelPayWallet = {
  Address,
  Asset,
  Contract,
  Keypair,
  Networks,
  StrKey,
  TransactionBuilder,
  Account,
  Operation,
  contract,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
  freighter: {
    isConnected,
    requestAccess,
    getAddress,
    getNetworkDetails,
    signTransaction,
    signAuthEntry,
  },
};
