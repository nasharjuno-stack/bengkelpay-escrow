// Integrasi dompet Freighter + panggilan kontrak Soroban.
// Bundel SDK/Freighter ada di /vendor/wallet.js (window.BengkelPayWallet).
const Wallet = (() => {
  const lib = window.BengkelPayWallet || null;
  const state = { address: null, network: null, contract: null, client: null };

  function available() {
    return Boolean(lib && lib.freighter);
  }

  async function connect() {
    if (!available()) throw new Error("Bundel dompet belum termuat (vendor/wallet.js).");
    const { isConnected, requestAccess, getNetworkDetails } = lib.freighter;
    const conn = await isConnected();
    if (conn.error) throw new Error(conn.error.message || "Freighter tidak merespons.");
    if (!conn.isConnected) throw new Error("Ekstensi Freighter tidak terpasang di browser ini.");
    const access = await requestAccess();
    if (access.error) throw new Error(access.error.message || "Akses dompet ditolak.");
    const net = await getNetworkDetails();
    if (net.error) throw new Error(net.error.message || "Gagal membaca jaringan dompet.");
    if (net.networkPassphrase !== lib.Networks.TESTNET) {
      throw new Error("Ganti jaringan Freighter ke TESTNET dulu.");
    }
    if (state.address !== access.address) {
      state.client = null;
      state.contract = null;
    }
    state.address = access.address;
    state.network = net;
    return state.address;
  }

  async function client(contractId, rpcUrl) {
    if (!state.address) throw new Error("Sambungkan Freighter dulu.");
    if (!state.client || state.contract !== contractId) {
      state.contract = contractId;
      state.client = await lib.contract.Client.from({
        contractId,
        rpcUrl,
        networkPassphrase: lib.Networks.TESTNET,
        publicKey: state.address,
        signTransaction: async (xdr, opts) => {
          const res = await lib.freighter.signTransaction(xdr, {
            networkPassphrase: opts.networkPassphrase,
            address: state.address,
          });
          if (res.error) throw new Error(res.error.message || "Transaksi ditolak dompet.");
          return { signedTxXdr: res.signedTxXdr, signerAddress: res.signerAddress };
        },
        signAuthEntry: async (entryXdr, opts) => {
          const res = await lib.freighter.signAuthEntry(entryXdr, {
            networkPassphrase: opts.networkPassphrase,
            address: state.address,
          });
          if (res.error) throw new Error(res.error.message || "Tanda tangan auth ditolak dompet.");
          if (!res.signedAuthEntry) throw new Error("Dompet tidak mengembalikan auth entry.");
          return { signedAuthEntry: res.signedAuthEntry, signerAddress: res.signerAddress };
        },
      });
    }
    return state.client;
  }

  async function readEscrow(contractId, rpcUrl, id) {
    const server = new lib.rpc.Server(rpcUrl);
    const c = new lib.Contract(contractId);
    const tx = new lib.TransactionBuilder(
      new lib.Account("GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H", "0"),
      { fee: "100", networkPassphrase: lib.Networks.TESTNET }
    )
      .addOperation(c.call("get_escrow", lib.nativeToScVal(BigInt(id), { type: "u64" })))
      .setTimeout(30)
      .build();
    const sim = await server.simulateTransaction(tx);
    if (!lib.rpc.Api.isSimulationSuccess(sim)) {
      const err = sim.error ? String(sim.error) : "simulasi gagal";
      throw new Error(err.includes("Error(Contract, #2)") ? "Escrow tidak ditemukan di kontrak." : err);
    }
    return lib.scValToNative(sim.result.retval);
  }

  async function createEscrow(contractId, rpcUrl, params) {
    const c = await client(contractId, rpcUrl);
    const tx = await c.create_escrow({
      buyer: new lib.Address(state.address).toScVal(),
      seller: new lib.Address(params.seller).toScVal(),
      arbiter: new lib.Address(params.arbiter).toScVal(),
      token: new lib.Address(lib.Asset.native().contractId(lib.Networks.TESTNET)).toScVal(),
      amount: lib.nativeToScVal(BigInt(params.amount), { type: "i128" }),
      code_hash: lib.nativeToScVal(params.codeHash, { type: "bytes" }),
      deadline: lib.nativeToScVal(BigInt(params.deadline), { type: "u64" }),
    });
    const sent = await tx.signAndSend();
    const rv = sent.getTransactionResponse?.returnValue;
    const id = rv ? Number(lib.scValToNative(rv)) : null;
    return { sent, id };
  }

  function accountAddress(value) {
    const s = String(value || "").trim();
    if (!lib.StrKey.isValidEd25519PublicKey(s)) {
      throw new Error(`Alamat tidak valid: "${s || "(kosong)"}" harus alamat akun Stellar G...`);
    }
    return s;
  }

  async function fund(contractId, rpcUrl, id) {
    const c = await client(contractId, rpcUrl);
    const tx = await c.fund({ id: lib.nativeToScVal(BigInt(id), { type: "u64" }) });
    const sent = await tx.signAndSend();
    return sent;
  }

  return { available, connect, readEscrow, createEscrow, accountAddress, fund, state };
})();
