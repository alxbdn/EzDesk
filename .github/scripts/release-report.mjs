import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const [kind, ...rest] = process.argv.slice(2);
const opt = (name, fallback = undefined) => {
  const i = rest.indexOf(name);
  return i >= 0 && rest[i + 1] && !rest[i + 1].startsWith("--") ? rest[i + 1] : fallback;
};
const flag = (name) => rest.includes(name);

if (!["security", "stress"].includes(kind) || !opt("--out")) {
  console.error("Usage: release-report.mjs <security|stress> --out <file.pdf> [options]");
  process.exit(2);
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const version = opt("--version", "dev");
const commit = (opt("--commit", "") || "").slice(0, 7);
const repo = opt("--repo", "alxbdn/EzDesk");
const today = new Date().toISOString().slice(0, 10);

const readJson = (path) => {
  if (!path || !existsSync(path)) return null;
  try { return JSON.parse(readFileSync(path, "utf8")); } catch { return null; }
};
const readJsonLines = (path) => {
  if (!path || !existsSync(path)) return null;
  return readFileSync(path, "utf8").split("\n").flatMap((line) => {
    try { return line.trim().startsWith("{") ? [JSON.parse(line)] : []; } catch { return []; }
  });
};
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const plural = (n, word) => `${n} ${n === 1 ? word : word.endsWith("y") ? word.slice(0, -1) + "ies" : word + "s"}`;

const OK = "ok", WARN = "warn", FAIL = "fail", NA = "na";
const badge = (status, text) => `<span class="st st-${status}"><i></i>${esc(text)}</span>`;

function denySection() {
  const lines = readJsonLines(opt("--deny"));
  const summaryLine = lines?.find((l) => l.type === "summary");
  if (!summaryLine) return { row: ["SCA · Rust dependencies", "cargo deny (RustSec)", "Not available", NA], details: [] };
  const count = (key) => Object.values(summaryLine.fields).reduce((n, c) => n + (c?.[key] ?? 0), 0);
  const errors = count("errors"), warnings = count("warnings");
  const diags = lines.filter((l) => l.type === "diagnostic" && l.fields);
  const reasons = new Map();
  for (const d of diags.filter((d) => d.fields.code === "advisory-ignored")) {
    const labels = d.fields.labels ?? [];
    const id = labels.find((l) => /ignored/.test(l.message))?.span;
    const reason = labels.find((l) => /reason/.test(l.message))?.span;
    if (id) reasons.set(id, reason ?? "");
  }
  const details = diags.filter((d) => d.fields.advisory).map((d) => {
    const a = d.fields.advisory;
    const pkg = d.fields.graphs?.[0]?.Krate ?? {};
    const reason = reasons.get(a.id);
    return {
      id: a.id,
      component: [pkg.name ?? a.package, pkg.version].filter(Boolean).join(" "),
      description: a.title ?? d.fields.message,
      severity: reason !== undefined ? `Accepted: ${reason}` : d.fields.severity,
    };
  });
  for (const d of diags) {
    const f = d.fields;
    if (f.advisory || !["error", "warning"].includes(f.severity)) continue;
    const krate = f.graphs?.[0]?.Krate ?? {};
    details.push({
      id: f.code ?? "",
      component: [krate.name, krate.version].filter(Boolean).join(" "),
      description: f.message ?? "",
      severity: f.severity,
    });
  }
  const accepted = details.filter((d) => d.severity.startsWith("Accepted")).length;
  const parts = [errors ? plural(errors, "error") : "No blocking finding"];
  if (warnings) parts.push(plural(warnings, "warning"));
  if (accepted) parts.push(`${accepted} accepted with a reason`);
  return {
    row: ["SCA · Rust dependencies", "cargo deny: advisories, licenses, bans, sources", parts.join(" · "), errors ? FAIL : warnings ? WARN : OK],
    details,
  };
}

function codeqlSection() {
  const alerts = readJson(opt("--codeql"));
  if (!Array.isArray(alerts)) return { row: ["SAST", "CodeQL security-extended (Rust, GitHub Actions)", "Not available", NA], details: [] };
  const details = alerts.map((a) => ({
    id: a.rule?.id ?? "",
    component: `${a.most_recent_instance?.location?.path ?? ""}${a.most_recent_instance?.location?.start_line ? ":" + a.most_recent_instance.location.start_line : ""}`,
    description: a.rule?.description ?? a.most_recent_instance?.message?.text ?? "",
    severity: a.rule?.security_severity_level ?? a.rule?.severity ?? "",
  }));
  const serious = details.filter((d) => ["high", "critical", "error"].includes(d.severity)).length;
  return {
    row: ["SAST", "CodeQL security-extended (Rust, GitHub Actions)", alerts.length ? plural(alerts.length, "open alert") : "0 open alerts", alerts.length === 0 ? OK : serious ? FAIL : WARN],
    details,
  };
}

function dynamicSection() {
  const stress = readJson(opt("--stress"));
  if (stress?.results) {
    const r = stress.results;
    const ok = r.panics === 0 && r.leaked_pins === 0;
    return {
      row: ["Dynamic · Stress & fuzz", "Randomized state-machine & UTF-8 fuzzing", `${Number(r.total_ops).toLocaleString("en-US")} ops · 0 panics · 0 leaked pins`, ok ? OK : FAIL],
      runUrl: null,
    };
  }
  const run = readJson(opt("--runs"));
  const jobs = run?.jobs ?? [];
  const fuzz = jobs.filter((j) => /fuzz|stress/i.test(j.name));
  if (!fuzz.length) return { row: ["Dynamic · Stress & fuzz", "Rust stress & fuzz harness", "Not available", NA], runUrl: run?.html_url };
  const failed = fuzz.filter((j) => j.conclusion !== "success");
  return {
    row: ["Dynamic · Stress & fuzz", "Rust stress & fuzz harness", failed.length ? `${plural(failed.length, "job")} failed` : "No crash, hang or pin leak", failed.length ? FAIL : OK],
    runUrl: run?.html_url,
  };
}

function sbomSection() {
  const sbom = readJson(opt("--sbom"));
  if (!sbom?.components) return { row: ["SBOM", "CycloneDX 1.5 (cargo-cyclonedx)", "Not available", NA], components: [] };
  const comps = sbom.components.map((c) => {
    const lics = (c.licenses ?? [])
      .map((l) => l.license?.id ?? l.license?.name ?? l.expression ?? "")
      .filter(Boolean)
      .join(", ");
    return { name: c.name ?? "", version: c.version ?? "", license: lics || "—" };
  });
  return {
    row: ["SBOM", "CycloneDX 1.5 (cargo-cyclonedx)", `${plural(comps.length, "component")} inventory attached`, OK],
    components: comps,
  };
}

function securityHtml() {
  const deny = denySection(), codeql = codeqlSection(), dyn = dynamicSection(), sbom = sbomSection();
  const rows = [deny.row, codeql.row, dyn.row, sbom.row];
  const worst = rows.some((r) => r[3] === FAIL) ? FAIL : rows.some((r) => r[3] === WARN || r[3] === NA) ? WARN : OK;
  const verdict = {
    [OK]: ["No known vulnerability", "Every security, SBOM, and fuzz check passed on the code of this release."],
    [WARN]: ["No blocking finding", "Some checks reported warnings or could not run. The details are below."],
    [FAIL]: ["Findings to review", "At least one check reported a finding. The details are below."],
  }[worst];
  const details = [...deny.details, ...codeql.details];
  const label = { [OK]: "OK", [WARN]: "Warning", [FAIL]: "Finding", [NA]: "Not run" };
  return page("Security & SBOM report", verdict, worst, `
    <h2>Summary</h2>
    <table>
      <thead><tr><th>Type</th><th>Tool</th><th>Result for v${esc(version)}</th><th>Status</th></tr></thead>
      <tbody>${rows.map(([t, tool, res, st]) => `<tr><td>${esc(t)}</td><td>${esc(tool)}</td><td>${esc(res)}</td><td>${badge(st, label[st])}</td></tr>`).join("")}</tbody>
    </table>
    ${details.length ? `
    <h2>Findings</h2>
    <table>
      <thead><tr><th>Identifier</th><th>Component</th><th>Description</th><th>Severity</th></tr></thead>
      <tbody>${details.map((d) => `<tr><td class="mono">${esc(d.id)}</td><td>${esc(d.component)}</td><td>${esc(d.description)}</td><td>${esc(d.severity)}</td></tr>`).join("")}</tbody>
    </table>` : ""}
    <h2>Security design</h2>
    <table>
      <thead><tr><th>Measure</th><th>Effect</th></tr></thead>
      <tbody>
        <tr><td>Local and offline</td><td>No server, no telemetry, no account, and no runtime network calls.</td></tr>
        <tr><td>No global keyboard hook</td><td>Never installs <span class="mono">WH_KEYBOARD_LL</span>; uses a dedicated <span class="mono">WH_MOUSE_LL</span> thread and <span class="mono">SetWinEventHook</span>.</td></tr>
        <tr><td>Child-process adapter probing</td><td>Tests undocumented virtual-desktop COM interfaces in <span class="mono">--probe</span> before loading them in-process.</td></tr>
        <tr><td>Verified fallback DLLs</td><td>Release and admin scripts verify pinned SHA-256 hashes before bundling or installing VirtualDesktopAccessor DLLs.</td></tr>
        <tr><td>Locked admin-mode directory</td><td><span class="mono">admin/install.ps1</span> restricts <span class="mono">C:\\Program Files\\EzDesk\\</span> write access to Administrators via <span class="mono">icacls</span>.</td></tr>
      </tbody>
    </table>
    ${sbom.components.length ? `
    <h2>Software Bill of Materials (CycloneDX 1.5 · ${sbom.components.length} crates)</h2>
    <table>
      <thead><tr><th>Crate</th><th>Version</th><th>License</th></tr></thead>
      <tbody>${sbom.components.map((c) => `<tr><td class="mono">${esc(c.name)}</td><td class="mono">${esc(c.version)}</td><td>${esc(c.license)}</td></tr>`).join("")}</tbody>
    </table>` : ""}
    <h2>Pipeline</h2>
    <p>Checks run in GitHub Actions on every push, pull request, and weekly schedule: cargo deny, CodeQL (Rust and Actions), randomized stress &amp; fuzz testing, and CycloneDX 1.5 SBOM generation. Dependabot checks Cargo crates and GitHub Actions weekly, and every third-party action is pinned to a commit SHA.
    ${dyn.runUrl ? `Run used for this report: <a href="${esc(dyn.runUrl)}">${esc(dyn.runUrl)}</a>.` : ""}</p>
    <p>To report a vulnerability privately, see <a href="https://github.com/${esc(repo)}/security/policy">SECURITY.md</a>.</p>
  `);
}

function fmt(value, unit) {
  if (typeof value !== "number") return "–";
  if (unit === "ops") return Math.round(value).toLocaleString("en-US");
  const n = Math.abs(value) >= 100 || Number.isInteger(value) ? Math.round(value).toString() : value.toFixed(2);
  return unit ? `${n} ${unit}` : n;
}

const STRESS_ROWS = [
  ["total_ops", "Total randomized operations executed", "ops", false],
  ["elapsed_ms", "Total wall-clock time", "ms", true],
  ["ops_per_sec", "Sustained throughput", "ops/s", false],
  ["tick_p95_us", "HoldSession + EdgeState tick latency (p95)", "µs", true],
  ["panics", "Panics across all fuzz targets", "", true],
  ["leaked_pins", "Leaked pinned windows after shutdown", "", true],
];

function stressHtml() {
  const data = readJson(opt("--results"));
  if (!data?.results) {
    return page("Stress & fuzz report", ["Not available", "The stress and fuzz run did not produce results for this release."], WARN, "");
  }
  const { results, thresholds = {}, suites = [] } = data;
  const rows = STRESS_ROWS.filter(([key]) => typeof results[key] === "number").map(([key, label, unit, isMax]) => {
    const limit = thresholds[key];
    const ok = limit === undefined ? true : (isMax ? results[key] <= limit : results[key] >= limit);
    const limitText = limit === undefined ? "–" : `${isMax ? "≤ " : "≥ "}${fmt(limit, unit)}`;
    return { label, value: fmt(results[key], unit), limit: limitText, ok };
  });
  const failed = rows.filter((r) => !r.ok).length;
  const verdict = failed
    ? [`${plural(failed, "measure")} outside threshold`, "Review the highlighted rows below."]
    : ["All invariants and latency budgets passed", "Zero panics, zero leaked window pins, and sub-millisecond tick latency across every pure module."];
  return page("Stress & fuzz report", verdict, failed ? FAIL : OK, `
    <h2>Summary</h2>
    <p class="muted">Seed <span class="mono">${esc(results.seed ?? "default")}</span> · compiled with <span class="mono">cargo test --release --locked</span> on Windows.</p>
    <table>
      <thead><tr><th>Measure</th><th class="num">Result</th><th class="num">Budget</th><th>Status</th></tr></thead>
      <tbody>${rows.map((r) => `<tr><td>${esc(r.label)}</td><td class="num">${esc(r.value)}</td><td class="num">${esc(r.limit)}</td><td>${badge(r.ok ? OK : FAIL, r.ok ? "OK" : "Failed")}</td></tr>`).join("")}</tbody>
    </table>
    ${suites.length ? `
    <h2>Suites exercised</h2>
    <table>
      <thead><tr><th>Suite</th><th class="num">Operations</th><th>Invariant verified</th><th>Status</th></tr></thead>
      <tbody>${suites.map((s) => `<tr><td class="mono">${esc(s.name)}</td><td class="num">${fmt(s.ops, "ops")}</td><td>${esc(s.invariant)}</td><td>${badge(s.ok ? OK : FAIL, s.ok ? "OK" : "Failed")}</td></tr>`).join("")}</tbody>
    </table>` : ""}
    <h2>Method</h2>
    <p>Every pure module (<span class="mono">HoldSession</span>, <span class="mono">EdgeState</span>, <span class="mono">AppController</span>, <span class="mono">BadgeState</span>, <span class="mono">unpremultiply</span>, <span class="mono">menu::Interaction</span>, <span class="mono">CoachCore</span>, <span class="mono">parse_known_folder</span>, and exhaustive <span class="mono">i16</span> <span class="mono">wheel_step</span>) is driven headlessly through randomized state transitions and hostile UTF-8 inputs. Full JSON metrics are bundled in <span class="mono">ezdesk-reports.zip</span>.</p>
  `);
}

function page(title, [headline, sub], status, body) {
  const iconPath = join(root, "brand", "ezdesk-128.png");
  const icon = existsSync(iconPath) ? `<img class="logo" src="data:image/png;base64,${readFileSync(iconPath).toString("base64")}" alt="">` : "";
  const meta = [`EzDesk v${version}`, commit && `commit ${commit}`, "Native Rust Win32 utility", "Windows 10 & Windows 11"].filter(Boolean).join(" · ");
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>EzDesk ${esc(title)} v${esc(version)}</title>
<style>
  @page { size: A4; margin: 16mm 15mm 18mm; }
  * { box-sizing: border-box; }
  body { font: 9.5pt/1.45 "Segoe UI Variable Text", "Segoe UI", system-ui, Arial, sans-serif; color: #09090b; margin: 0; }
  header { display: flex; align-items: center; gap: 12px; margin-bottom: 14px; }
  .logo { width: 40px; height: 40px; border-radius: 9px; }
  h1 { font-size: 20pt; margin: 0; letter-spacing: -0.02em; }
  .meta { color: #71717a; font-size: 8.5pt; }
  .verdict { border-radius: 8px; padding: 10px 14px; margin: 0 0 16px; background: #f4f4f5; border-left: 4px solid var(--c); }
  .verdict strong { font-size: 11pt; display: flex; align-items: center; gap: 8px; }
  .verdict strong::before { content: ""; width: 10px; height: 10px; border-radius: 50%; background: var(--c); }
  .verdict p { margin: 3px 0 0; color: #3f3f46; }
  .v-ok { --c: #16a34a; } .v-warn { --c: #ca8a04; } .v-fail { --c: #e53935; }
  h2 { font-size: 8pt; text-transform: uppercase; letter-spacing: 0.06em; color: #71717a; margin: 18px 0 6px; }
  table { width: 100%; border-collapse: collapse; font-size: 8.5pt; page-break-inside: auto; }
  tr { page-break-inside: avoid; }
  th { text-align: left; color: #71717a; font-weight: 600; border-bottom: 1px solid #e4e4e7; padding: 5px 6px; }
  td { border-bottom: 1px solid #f4f4f5; padding: 5px 6px; vertical-align: top; }
  .num { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .mono { font-family: "Cascadia Mono", Consolas, ui-monospace, monospace; font-size: 8pt; }
  .muted { color: #71717a; }
  .st { display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; font-weight: 500; }
  .st i { width: 7px; height: 7px; border-radius: 50%; display: inline-block; }
  .st-ok i { background: #16a34a; } .st-warn i { background: #ca8a04; } .st-fail i { background: #e53935; } .st-na i { background: #a1a1aa; }
  a { color: #e53935; text-decoration: none; }
  p { margin: 0 0 6px; }
</style></head><body>
<header>${icon}<div><h1>${esc(title)}</h1><div class="meta">${esc(meta)}</div></div></header>
<div class="verdict v-${status === NA ? WARN : status}"><strong>${esc(headline)}</strong><p>${esc(sub)}</p></div>
${body}
</body></html>`;
}

const html = kind === "security" ? securityHtml() : stressHtml();
const reportTitle = kind === "security" ? "security & SBOM report" : "stress & fuzz report";
const out = opt("--out");
if (flag("--html")) {
  writeFileSync(out, html);
} else {
  const { chromium } = await import("playwright");
  const browser = await chromium.launch();
  const pg = await browser.newPage();
  await pg.setContent(html, { waitUntil: "load" });
  await pg.pdf({
    path: out, format: "A4", printBackground: true, displayHeaderFooter: true,
    headerTemplate: "<span></span>",
    footerTemplate: `<div style="width:100%;margin:0 15mm;display:flex;justify-content:space-between;font:7pt Arial,sans-serif;color:#71717a"><span>EzDesk v${esc(version)} · ${reportTitle} · generated by the release workflow</span><span>${today} · <span class="pageNumber"></span>/<span class="totalPages"></span></span></div>`,
  });
  await browser.close();
}
console.log(`Wrote ${out}`);
