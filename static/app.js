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

function formatDuration(seconds) {
  const s = Math.max(0, Math.floor(seconds || 0));
  if (s >= 3600) return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
  if (s >= 60) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${s}s`;
}

function shortServerId(id) {
  if (!id) return "-";
  if (id.length <= 14) return id;
  return `${id.slice(0, 12)}...`;
}

function makeBadge(text, cls) {
  const span = document.createElement("span");
  span.className = "badge " + cls;
  span.textContent = text;
  return span;
}

function eventBadgeClass(eventType) {
  if (eventType === "player_join" || eventType === "server_start") return "badge-active";
  if (eventType === "player_leave" || eventType === "server_stop") return "badge-warn";
  return "badge-unknown";
}

function eventLabel(eventType) {
  if (eventType === "player_join") return "join";
  if (eventType === "player_leave") return "leave";
  if (eventType === "server_start") return "boot";
  if (eventType === "server_stop") return "stop";
  return eventType;
}

let lastServersData = null;

function renderRobloxData(data) {
  if (!data) return;
  const filter = document.getElementById("roblox-filter").value;

  const filteredServers = data.servers.filter((srv) => {
    if (filter === "live") return !srv.is_studio;
    if (filter === "studio") return srv.is_studio;
    return true;
  });

  const filteredEvents = data.recent_events.filter((ev) => {
    if (filter === "live") return !ev.is_studio;
    if (filter === "studio") return ev.is_studio;
    return true;
  });

  const filteredPlayers = filteredServers.reduce((acc, srv) => acc + (srv.player_count || 0), 0);
  document.getElementById("roblox-summary").textContent =
    `${filteredServers.length} active (${data.live_server_count} live, ${data.studio_server_count} studio) • ${filteredPlayers} players`;

  const serverTbody = document.getElementById("roblox-server-list");
  serverTbody.innerHTML = "";
  if (filteredServers.length === 0) {
    const tr = document.createElement("tr");
    const td = document.createElement("td");
    td.colSpan = 5;
    td.textContent = "No active servers";
    tr.appendChild(td);
    serverTbody.appendChild(tr);
  } else {
    for (const srv of filteredServers) {
      const tr = document.createElement("tr");

      const idTd = document.createElement("td");
      const idCode = document.createElement("code");
      idCode.textContent = shortServerId(srv.server_id);
      idCode.title = `${srv.server_id} (Place ${srv.place_id})`;
      idTd.appendChild(idCode);
      tr.appendChild(idTd);

      const envTd = document.createElement("td");
      envTd.appendChild(
        makeBadge(srv.is_studio ? "STUDIO" : "LIVE", srv.is_studio ? "badge-studio" : "badge-active")
      );
      if (srv.is_private_server) {
        const priv = document.createElement("small");
        priv.className = "muted-inline";
        priv.textContent = "PRIV";
        envTd.appendChild(priv);
      }
      tr.appendChild(envTd);

      const phaseTd = document.createElement("td");
      phaseTd.textContent = `${srv.phase} • ${srv.level}`;
      tr.appendChild(phaseTd);

      const playersTd = document.createElement("td");
      const countText = document.createElement("div");
      countText.textContent = `${srv.player_count} online`;
      playersTd.appendChild(countText);
      if (Array.isArray(srv.players) && srv.players.length > 0) {
        const chips = document.createElement("div");
        chips.className = "player-chips";
        for (const p of srv.players) {
          const chip = document.createElement("span");
          chip.className = "player-chip";
          chip.textContent = p.display_name && p.display_name !== p.name
            ? `${p.display_name} (@${p.name})`
            : (p.name || String(p.user_id));
          chip.title = `UserId: ${p.user_id}`;
          chips.appendChild(chip);
        }
        playersTd.appendChild(chips);
      }
      tr.appendChild(playersTd);

      const seenTd = document.createElement("td");
      const ago = Math.max(0, (data.timestamp || 0) - (srv.last_seen_at || 0));
      seenTd.textContent = `${formatDuration(srv.uptime_sec)} up • ${ago}s ago`;
      tr.appendChild(seenTd);

      serverTbody.appendChild(tr);
    }
  }

  document.getElementById("roblox-events-summary").textContent = `${filteredEvents.length} recent`;
  const eventTbody = document.getElementById("roblox-event-list");
  eventTbody.innerHTML = "";
  if (filteredEvents.length === 0) {
    const tr = document.createElement("tr");
    const td = document.createElement("td");
    td.colSpan = 4;
    td.textContent = "No events yet";
    tr.appendChild(td);
    eventTbody.appendChild(tr);
  } else {
    for (const ev of filteredEvents.slice(0, 100)) {
      const tr = document.createElement("tr");

      const timeTd = document.createElement("td");
      timeTd.textContent = new Date((ev.ts || 0) * 1000).toLocaleTimeString();
      tr.appendChild(timeTd);

      const typeTd = document.createElement("td");
      typeTd.appendChild(makeBadge(eventLabel(ev.event_type), eventBadgeClass(ev.event_type)));
      tr.appendChild(typeTd);

      const playerTd = document.createElement("td");
      if (ev.user_id != null) {
        const label = ev.display_name && ev.name && ev.display_name !== ev.name
          ? `${ev.display_name} (@${ev.name})`
          : (ev.name || ev.display_name || String(ev.user_id));
        playerTd.textContent = label;
        playerTd.title = `UserId: ${ev.user_id}`;
      } else {
        playerTd.textContent = "-";
      }
      tr.appendChild(playerTd);

      const ctxTd = document.createElement("td");
      const envTag = ev.is_studio ? "Studio" : "Live";
      const ctxParts = [envTag, shortServerId(ev.server_id)];
      if (ev.level) ctxParts.push(ev.level);
      if (ev.phase) ctxParts.push(ev.phase);
      ctxTd.textContent = ctxParts.join(" • ");
      ctxTd.title = ev.server_id;
      tr.appendChild(ctxTd);

      eventTbody.appendChild(tr);
    }
  }
}

async function refreshServers() {
  try {
    const res = await fetch("/api/servers", { cache: "no-store" });
    if (!res.ok) throw new Error("HTTP " + res.status);
    lastServersData = await res.json();
    renderRobloxData(lastServersData);
  } catch (_err) {
    // Keep last rendered state on transient poll failure
  }
}

document.getElementById("roblox-filter").addEventListener("change", () => {
  renderRobloxData(lastServersData);
});

function refreshAll() {
  refreshSystem();
  refreshServers();
}

refreshAll();
setInterval(refreshAll, 3000);
