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

async function loadConfig() {
  try {
    const cfg = await api("/api/config");
    $("#contract-id").textContent = cfg.contract;
    $("#explorer-link").href = cfg.explorer;
    $("#network-label").textContent = cfg.network;
  } catch {
    $("#contract-id").textContent = "konfigurasi tidak tersedia";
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
setupForm();
loadConfig();
loadOrders();
