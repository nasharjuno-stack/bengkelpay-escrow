const $ = (sel) => document.querySelector(sel);

const STATUS_LABELS = {
  pending: "menunggu",
  funded: "didanai",
  released: "selesai",
  refunded: "dikembalikan",
  disputed: "sengketa",
  resolved: "diputuskan",
  cancelled: "dibatalkan",
};

async function api(path, options) {
  const res = await fetch(path, options);
  const body = await res.json().catch(() => ({}));
  if (!res.ok) {
    const detail = body.errors ? body.errors.join("; ") : body.error || res.statusText;
    throw new Error(detail);
  }
  return body;
}

function fmtAmount(stroops) {
  const xlm = Number(stroops) / 1e7;
  return `${xlm.toLocaleString("id-ID", { maximumFractionDigits: 2 })} XLM`;
}

function renderOrders(orders) {
  const list = $("#order-list");
  list.innerHTML = "";
  if (!orders.length) {
    const li = document.createElement("li");
    li.className = "empty";
    li.textContent = "Belum ada pesanan.";
    list.appendChild(li);
    return;
  }
  for (const order of orders) {
    const li = document.createElement("li");
    li.className = "order";

    const top = document.createElement("div");
    top.className = "order-top";
    const id = document.createElement("span");
    id.className = "order-id";
    id.textContent = `Pesanan #${order.id}`;
    const status = document.createElement("span");
    status.className = `status status-${order.status}`;
    status.textContent = STATUS_LABELS[order.status] || order.status;
    top.append(id, status);

    const amount = document.createElement("span");
    amount.className = "order-amount";
    amount.textContent = fmtAmount(order.amount);

    const meta = document.createElement("span");
    meta.className = "order-meta mono";
    meta.textContent = `buyer ${order.buyer.slice(0, 8)}...  seller ${order.seller.slice(0, 8)}...`;

    li.append(top, amount, meta);
    list.appendChild(li);
  }
}

function renderKpis(orders) {
  const count = (status) => orders.filter((o) => o.status === status).length;
  $("#kpi-total").textContent = orders.length;
  $("#kpi-funded").textContent = count("funded");
  $("#kpi-released").textContent = count("released");
  $("#kpi-disputed").textContent = count("disputed");
}

async function loadOrders() {
  try {
    const { orders } = await api("/api/orders");
    renderOrders(orders);
    renderKpis(orders);
  } catch (err) {
    $("#order-list").innerHTML = `<li class="empty">Gagal memuat: ${err.message}</li>`;
  }
}

const FALLBACK_CONFIG = {
  network: "testnet",
  contract: "CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB",
  explorer:
    "https://stellar.expert/explorer/testnet/contract/CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB",
};

async function loadConfig() {
  try {
    const cfg = await api("/api/config");
    $("#contract-id").textContent = cfg.contract;
    $("#explorer-link").href = cfg.explorer;
    $("#network-label").textContent = cfg.network;
    return cfg;
  } catch {
    // Demo statis (GitHub Pages) tidak punya backend; tetap izinkan escrow on-chain.
    $("#contract-id").textContent = FALLBACK_CONFIG.contract;
    $("#explorer-link").href = FALLBACK_CONFIG.explorer;
    $("#network-label").textContent = `${FALLBACK_CONFIG.network} (demo statis)`;
    return FALLBACK_CONFIG;
  }
}

function setupForm() {
  const form = $("#order-form");
  const msg = $("#form-msg");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    msg.className = "form-msg";
    msg.textContent = "Menyimpan...";
    const data = new FormData(form);
    const payload = {
      buyer: (data.get("buyer") || "").trim(),
      seller: (data.get("seller") || "").trim(),
      arbiter: (data.get("arbiter") || "").trim(),
      amount: Number(data.get("amount")),
      deadline: Number(data.get("deadline")),
      code_hash: (data.get("code_hash") || "").trim().toLowerCase(),
    };
    try {
      const order = await api("/api/orders", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      msg.className = "form-msg ok";
      msg.textContent = `Pesanan #${order.id} tersimpan.`;
      form.reset();
      loadOrders();
    } catch (err) {
      msg.className = "form-msg err";
      msg.textContent = err.message;
    }
  });
}

$("#refresh-btn").addEventListener("click", loadOrders);

// -- escrow on-chain ------------------------------------------------------
const RPC_URL = "https://soroban-testnet.stellar.org";
let contractId = null;
let shownEscrow = null; // escrow yang benar-benar sedang ditampilkan

function setFundEnabled(enabled) {
  const btn = $("#onchain-fund");
  btn.disabled = !enabled;
  btn.textContent = shownEscrow ? `Danai escrow #${shownEscrow.id}` : "Danai (fund)";
}

function onchainMsg(text, kind) {
  const el = $("#onchain-msg");
  el.className = kind ? `form-msg ${kind}` : "form-msg";
  el.textContent = text;
}

function createMsg(text, kind) {
  const el = $("#create-msg");
  el.className = kind ? `form-msg ${kind}` : "form-msg";
  el.textContent = text;
}

function statusName(raw) {
  // scValToNative: enum unit = ["Funded"], enum berisi = {tag: ...} / ["Tag", nilai], string = teks.
  if (Array.isArray(raw)) return String(raw[0]);
  if (raw && typeof raw === "object") return String(raw.tag ?? raw[0] ?? raw);
  return String(raw);
}

function renderEscrow(data) {
  const body = $("#onchain-body");
  body.innerHTML = "";
  const fields = {
    id: data.id,
    status: statusName(data.status).toLowerCase(),
    amount: fmtAmount(data.amount),
    buyer: data.buyer,
    seller: data.seller,
    arbiter: data.arbiter,
    deadline: new Date(Number(data.deadline) * 1000).toLocaleString("id-ID"),
  };
  for (const [key, value] of Object.entries(fields)) {
    const row = document.createElement("div");
    row.className = "onchain-row";
    const k = document.createElement("span");
    k.className = "muted";
    k.textContent = key;
    const v = document.createElement("span");
    v.textContent = String(value);
    row.append(k, v);
    body.appendChild(row);
  }
  $("#onchain-chip").textContent = fields.status;
  shownEscrow = { id: Number(data.id), status: fields.status, buyer: String(data.buyer) };
  setFundEnabled(fields.status === "created");
}

function setupWallet() {
  $("#wallet-btn").addEventListener("click", async () => {
    try {
      const address = await Wallet.connect();
      $("#wallet-address").textContent = `${address.slice(0, 8)}...${address.slice(-6)}`;
      $("#wallet-btn").textContent = "Dompet tersambung";
      $("#wallet-btn").disabled = true;
      $("#create-btn").disabled = false;
      $("#create-chip").textContent = "dompet tersambung";
    } catch (err) {
      $("#wallet-address").textContent = err.message;
    }
  });

  $("#create-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!contractId) return createMsg("Konfigurasi kontrak belum termuat.", "err");
    if (!Wallet.state.address) return createMsg("Sambungkan Freighter dulu.", "err");
    let seller, arbiter, amount, deadline, codeHash;
    try {
      seller = Wallet.accountAddress($("#create-seller").value);
      arbiter = Wallet.accountAddress($("#create-arbiter").value);
      if (seller === arbiter) throw new Error("Seller dan arbiter harus berbeda.");
      if (seller === Wallet.state.address || arbiter === Wallet.state.address) {
        throw new Error("Seller/arbiter tidak boleh sama dengan dompet buyer.");
      }
      const rawAmount = $("#create-amount").value.trim();
      const am = /^(\d*)(?:\.(\d{0,7}))?$/.exec(rawAmount);
      if (!am || (!am[1] && !am[2])) throw new Error("Nominal harus angka desimal, maksimal 7 desimal.");
      const stroops = BigInt(am[1] || "0") * 10000000n + BigInt((am[2] || "").padEnd(7, "0"));
      if (stroops < 1n) throw new Error("Nominal minimal 0,0000001 XLM (1 stroop).");
      if (stroops > (1n << 127n) - 1n) throw new Error("Nominal terlalu besar (maks i128).");
      amount = stroops.toString();
      const deadlineMs = new Date($("#create-deadline").value).getTime();
      if (!Number.isFinite(deadlineMs)) throw new Error("Isi batas waktu (deadline).");
      deadline = Math.floor(deadlineMs / 1000);
      if (deadline <= Math.floor(Date.now() / 1000)) throw new Error("Batas waktu harus di masa depan.");
      const hex = ($("#create-code-hash").value.trim() || "0".repeat(64));
      if (!/^[0-9a-fA-F]{64}$/.test(hex)) throw new Error("code_hash harus 64 karakter hex.");
      codeHash = Uint8Array.from(hex.match(/../g).map((h) => parseInt(h, 16)));
    } catch (err) {
      return createMsg(err.message, "err");
    }
    createMsg("Menunggu tanda tangan Freighter...");
    $("#create-btn").disabled = true;
    let id = null;
    let hash = null;
    try {
      const sent = await Wallet.createEscrow(contractId, RPC_URL, { seller, arbiter, amount, deadline, codeHash });
      id = sent.id;
      hash = sent.sent.sendTransactionResponse?.hash;
      createMsg(`Escrow dibuat${id ? ` #${id}` : ""} (tx ${hash || "terkirim"}). Membaca ulang...`, "ok");
    } catch (err) {
      createMsg(err.message, "err");
      $("#create-btn").disabled = !Wallet.state.address;
      return;
    }
    if (!id) {
      createMsg(`Escrow dibuat (tx ${hash || "terkirim"}), tapi id tidak terbaca dari transaksi. Baca manual di explorer.`, "err");
      $("#create-btn").disabled = !Wallet.state.address;
      return;
    }
    $("#onchain-id").value = String(id);
    $("#onchain-id").dispatchEvent(new Event("input"));
    try {
      const data = await Wallet.readEscrow(contractId, RPC_URL, id);
      renderEscrow(data);
      createMsg(`Escrow #${id} dibuat dan terbaca (tx ${hash || "terkirim"}).`, "ok");
    } catch (err) {
      createMsg(`Escrow #${id} SUDAH dibuat (tx ${hash || "terkirim"}), tapi baca ulang gagal: ${err.message}. Jangan buat ulang; baca escrow #${id} manual.`, "err");
    } finally {
      $("#create-btn").disabled = !Wallet.state.address;
    }
  });

  $("#onchain-id").addEventListener("input", () => {
    shownEscrow = null;
    setFundEnabled(false);
    $("#onchain-chip").textContent = "belum dibaca";
    $("#onchain-body").innerHTML = "";
  });

  $("#onchain-read").addEventListener("click", async () => {
    const id = Number($("#onchain-id").value);
    if (!contractId) return onchainMsg("Konfigurasi kontrak belum termuat.", "err");
    if (!Number.isInteger(id) || id < 1) return onchainMsg("Isi nomor escrow (bulat >= 1).", "err");
    onchainMsg("Membaca kontrak...");
    try {
      const data = await Wallet.readEscrow(contractId, RPC_URL, id);
      renderEscrow(data);
      onchainMsg("Data dibaca langsung dari kontrak testnet.", "ok");
    } catch (err) {
      $("#onchain-body").textContent = "Gagal membaca.";
      $("#onchain-chip").textContent = "galat";
      onchainMsg(err.message, "err");
    }
  });

  $("#onchain-fund").addEventListener("click", async () => {
    const id = Number($("#onchain-id").value);
    if (!contractId) return onchainMsg("Konfigurasi kontrak belum termuat.", "err");
    if (!Number.isInteger(id) || id < 1) return onchainMsg("Isi nomor escrow (bulat >= 1).", "err");
    if (!shownEscrow || shownEscrow.id !== id) {
      return onchainMsg(`Baca escrow #${id} dulu sebelum mendanai.`, "err");
    }
    if (shownEscrow.status !== "created") {
      return onchainMsg(`Escrow #${id} berstatus ${shownEscrow.status}, tidak bisa didanai.`, "err");
    }
    if (!Wallet.state.address) {
      return onchainMsg("Sambungkan Freighter dulu.", "err");
    }
    if (Wallet.state.address !== shownEscrow.buyer) {
      return onchainMsg(
        `Dompet tersambung bukan buyer escrow #${id} (buyer ${shownEscrow.buyer.slice(0, 8)}..., dompet ${Wallet.state.address.slice(0, 8)}...).`,
        "err"
      );
    }
    onchainMsg("Menunggu tanda tangan Freighter...");
    let hash = null;
    try {
      const sent = await Wallet.fund(contractId, RPC_URL, id);
      hash = sent.sendTransactionResponse?.hash;
      onchainMsg(`Fund terkirim: ${hash || "transaksi terkirim"}. Membaca ulang status...`, "ok");
      setFundEnabled(false);
    } catch (err) {
      return onchainMsg(err.message, "err");
    }
    try {
      const data = await Wallet.readEscrow(contractId, RPC_URL, id);
      renderEscrow(data);
      onchainMsg(`Danai escrow #${id} selesai. Status sekarang: ${statusName(data.status).toLowerCase()}.`, "ok");
    } catch (err) {
      onchainMsg(
        `Fund sudah terkirim (${hash || "hash tidak tersedia"}), tapi baca ulang status gagal: ${err.message}. Cek explorer sebelum ulangi.`,
        "err"
      );
    }
  });
}

const loadConfigDone = loadConfig().then((cfg) => {
  contractId = cfg?.contract || null;
});

loadConfigDone.then(setupWallet);
setupForm();
loadOrders();
