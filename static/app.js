function badgeClass(status) {
  if (status === "active") return "badge-active";
  if (status === "inactive" || status === "failed") return "badge-inactive";
  if (status === "activating" || status === "deactivating") return "badge-warn";
  return "badge-unknown";
}

function setProgress(id, percent) {
  const el = document.getElementById(id);
  const clamped = Math.max(0, Math.min(100, percent || 0));
  el.value = clamped.toFixed(1);
}

async function refreshSystem() {
  const statusEl = document.getElementById("conn-status");

  try {
    const res = await fetch("/api/system", { cache: "no-store" });
    if (!res.ok) throw new Error("HTTP " + res.status);
    const data = await res.json();

    statusEl.textContent = `Live (3s) • ${new Date(data.timestamp * 1000).toLocaleTimeString()}`;
    document.getElementById("host-subtitle").textContent =
      `${data.hostname} • uptime ${data.uptime_human}`;

    document.getElementById("cores-label").textContent =
      `${data.cpu.cores} ${data.cpu.cores === 1 ? "core" : "cores"}`;
    document.getElementById("cpu-text").textContent = `${data.cpu.percent.toFixed(1)}%`;
    setProgress("cpu-bar", data.cpu.percent);

    document.getElementById("mem-text").textContent =
      `${data.memory.used_mb.toFixed(0)} / ${data.memory.total_mb.toFixed(0)} MB (${data.memory.percent.toFixed(1)}%)`;
    setProgress("mem-bar", data.memory.percent);

    document.getElementById("swap-text").textContent =
      `${data.swap.used_mb.toFixed(0)} / ${data.swap.total_mb.toFixed(0)} MB (${data.swap.percent.toFixed(1)}%)`;
    setProgress("swap-bar", data.swap.percent);

    document.getElementById("disk-label").textContent = `Disk (${data.disk.mount})`;
    document.getElementById("disk-text").textContent =
      `${data.disk.used_gb.toFixed(1)} / ${data.disk.total_gb.toFixed(1)} GB (${data.disk.percent.toFixed(1)}%)`;
    setProgress("disk-bar", data.disk.percent);

    document.getElementById("kv-hostname").textContent = data.hostname;
    document.getElementById("kv-uptime").textContent = data.uptime_human;
    document.getElementById("kv-load").textContent =
      data.cpu.load_avg.map((n) => n.toFixed(2)).join(" / ");
    document.getElementById("kv-avail").textContent =
      `${data.memory.available_mb.toFixed(0)} MB`;

    const tbody = document.getElementById("service-list");
    tbody.innerHTML = "";
    let activeCount = 0;

    for (const svc of data.services) {
      if (svc.status === "active") activeCount++;
      const tr = document.createElement("tr");

      const nameTd = document.createElement("td");
      const code = document.createElement("code");
      code.textContent = svc.name;
      nameTd.appendChild(code);

      const statusTd = document.createElement("td");
      const badge = document.createElement("span");
      badge.className = "badge " + badgeClass(svc.status);
      badge.textContent = svc.status;
      statusTd.appendChild(badge);

      tr.appendChild(nameTd);
      tr.appendChild(statusTd);
      tbody.appendChild(tr);
    }

    document.getElementById("svc-summary").textContent =
      `${activeCount}/${data.services.length} active`;
  } catch (_err) {
    statusEl.textContent = "Disconnected";
  }
}

refreshSystem();
setInterval(refreshSystem, 3000);
