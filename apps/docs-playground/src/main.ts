import "./style.css";
import init, {
  LandXmlAlignment,
  Spcs2022Engine,
  computeCombinedScale2022,
  gridToGroundAboutPivot,
  sageUmbrellaProdOemPubkey,
  verifyOemLicense,
  verifyOemLicenseWithPubkey,
  type AlignmentSummary,
  type CombinedScaleReport2022,
  type LinearUnitName,
  type ProjectedCoordinate2022,
  type SamplePoint,
  type Spcs2022ZoneInfo,
} from "civil-coords";
import sampleXml from "../../../oracle/dot_highway_sample_12.xml?raw";

const WORKER_API_BASE = "";

function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

const EMBED_SNIPPETS: Record<"npm" | "pip" | "cargo", string> = {
  npm: `import init, { Spcs2022Engine } from "civil-coords";
await init();
const engine = Spcs2022Engine.builtin();
const pt = engine.projectForward("MD", 39.29, -76.6125, 2020.0, "Meter");`,
  pip: `import civil_coords
engine = civil_coords.Spcs2022Engine.builtin()
pt = engine.project_forward("MD", 39.29, -76.6125, 2020.0, "Meter")
print(f"E={pt.easting:.4f} m, N={pt.northing:.4f} m, k={pt.point_scale_k:.8f}")`,
  cargo: `use civil_geodesy::{LinearUnit, Spcs2022Zone};
let zone = Spcs2022Zone::from_id("MD")?;
let pt = zone.project_forward(39.29, -76.6125, Some(2020.0), LinearUnit::Meter)?;
println!("E={:.4} m, N={:.4} m, k={:.8}", pt.easting, pt.northing, pt.point_scale_k);`,
};

function setupEmbedCard() {
  const pkgBtns = Array.from(document.querySelectorAll<HTMLButtonElement>(".embed-pkg"));
  const codeEl = document.getElementById("embed-code-snippet");
  const copyBtn = document.getElementById("btn-copy-embed") as HTMLButtonElement | null;
  if (!codeEl || !copyBtn || pkgBtns.length === 0) return;

  let activeLang: "npm" | "pip" | "cargo" = "npm";
  let resetTimer: number | undefined;

  for (const btn of pkgBtns) {
    btn.addEventListener("click", () => {
      const lang = btn.dataset.embedLang;
      if (lang !== "npm" && lang !== "pip" && lang !== "cargo") return;
      activeLang = lang;
      for (const b of pkgBtns) {
        const isSelected = b === btn;
        b.classList.toggle("active", isSelected);
        b.setAttribute("aria-selected", String(isSelected));
      }
      codeEl.textContent = EMBED_SNIPPETS[activeLang];
    });
  }

  copyBtn.addEventListener("click", async () => {
    const text = EMBED_SNIPPETS[activeLang];
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        const ta = document.createElement("textarea");
        ta.value = text;
        ta.setAttribute("readonly", "");
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        document.body.removeChild(ta);
      }
      copyBtn.textContent = "Copied!";
      copyBtn.classList.add("copied");
      if (resetTimer !== undefined) window.clearTimeout(resetTimer);
      resetTimer = window.setTimeout(() => {
        copyBtn.textContent = "Copy";
        copyBtn.classList.remove("copied");
      }, 1800);
    } catch {
      copyBtn.textContent = "Copy failed";
    }
  });
}

async function bootstrap() {
  setupEmbedCard();
  await init();

  const engine = Spcs2022Engine.builtin();
  const allZones = engine.listZones() as Spcs2022ZoneInfo[];
  let alignment = LandXmlAlignment.fromXml(sampleXml);

  // --- Tabs ---
  const tabBtns = Array.from(document.querySelectorAll<HTMLButtonElement>(".tab-btn"));
  const tabPanels = Array.from(document.querySelectorAll<HTMLElement>(".tab-panel"));
  const activateTab = (key: string) => {
    for (const b of tabBtns) {
      const active = b.dataset.tab === key;
      b.classList.toggle("active", active);
      b.setAttribute("aria-selected", String(active));
    }
    for (const p of tabPanels) {
      p.classList.toggle("active", p.id === `tab-${key}`);
    }
  };
  for (const b of tabBtns) {
    b.addEventListener("click", () => activateTab(b.dataset.tab || "spcs"));
  }

  // --- Tab 1: SPCS2022 (953 Built-In Zones) & Grid-to-Ground ---
  const stateFilterSel = document.getElementById("spcs-state-filter") as HTMLSelectElement;
  const searchIn = document.getElementById("spcs-zone-search") as HTMLInputElement;
  const zoneSel = document.getElementById("spcs-zone") as HTMLSelectElement;
  const zoneCountEl = document.getElementById("spcs-zone-count") as HTMLSpanElement;
  const quickChips = Array.from(document.querySelectorAll<HTMLButtonElement>("[data-quick-zone]"));

  const latIn = document.getElementById("spcs-lat") as HTMLInputElement;
  const lonIn = document.getElementById("spcs-lon") as HTMLInputElement;
  const epochIn = document.getElementById("spcs-epoch") as HTMLInputElement;
  const unitSel = document.getElementById("spcs-unit") as HTMLSelectElement;
  const heightTypeSel = document.getElementById("spcs-height-type") as HTMLSelectElement;
  const hValIn = document.getElementById("spcs-h-val") as HTMLInputElement;
  const geoidNIn = document.getElementById("spcs-geoid-n") as HTMLInputElement;
  const wrapGeoid = document.getElementById("wrap-geoid-n") as HTMLLabelElement;
  const lblHPrimary = document.getElementById("lbl-h-primary") as HTMLSpanElement;
  const pivotDnIn = document.getElementById("spcs-pivot-dn") as HTMLInputElement;
  const pivotDeIn = document.getElementById("spcs-pivot-de") as HTMLInputElement;
  const spcsErrEl = document.getElementById("spcs-error") as HTMLDivElement;

  const stateSet = Array.from(new Set(allZones.map((z) => z.state_prefix))).sort();
  for (const st of stateSet) {
    const opt = document.createElement("option");
    opt.value = st;
    const count = allZones.filter((z) => z.state_prefix === st).length;
    opt.textContent = `${st} (${count})`;
    stateFilterSel.appendChild(opt);
  }

  const populateZoneDropdown = (preferredId?: string) => {
    const st = stateFilterSel.value;
    const q = searchIn.value.trim().toLowerCase();
    const filtered = allZones.filter((z) => {
      if (st && z.state_prefix !== st) return false;
      if (!q) return true;
      return (
        z.zone_id.toLowerCase().includes(q) ||
        z.zone_code.toLowerCase().includes(q) ||
        z.zone_name.toLowerCase().includes(q)
      );
    });

    const prev = preferredId || zoneSel.value;
    zoneSel.innerHTML = "";
    for (const z of filtered) {
      const opt = document.createElement("option");
      opt.value = z.zone_id;
      opt.textContent = `[${z.zone_code}] ${z.zone_id}: ${z.zone_name} (${z.trf} / ${z.proj_type})`;
      zoneSel.appendChild(opt);
    }
    zoneCountEl.textContent = String(filtered.length);
    if (prev && filtered.some((z) => z.zone_id === prev)) {
      zoneSel.value = prev;
    }
  };

  // Default to Maryland (MD - 240001) on initial load
  populateZoneDropdown("MD");
  zoneSel.value = "MD";

  const selectZoneById = (zoneId: string, presetCoords?: { lat: number; lon: number }) => {
    stateFilterSel.value = "";
    searchIn.value = "";
    populateZoneDropdown(zoneId);
    zoneSel.value = zoneId;
    for (const ch of quickChips) {
      ch.classList.toggle("active", ch.dataset.quickZone === zoneId);
    }
    if (presetCoords) {
      latIn.value = String(presetCoords.lat);
      lonIn.value = String(presetCoords.lon);
    } else {
      const z = allZones.find((x) => x.zone_id === zoneId);
      if (z) {
        latIn.value = String(z.lat_0_deg);
        lonIn.value = String(z.lon_0_deg);
      }
    }
    runSpcsCalc();
  };

  for (const ch of quickChips) {
    ch.addEventListener("click", () => {
      const id = ch.dataset.quickZone || "MD";
      if (id === "MD") {
        selectZoneById("MD", { lat: 39.29, lon: -76.6125 });
      } else {
        selectZoneById(id);
      }
    });
  }

  stateFilterSel.addEventListener("change", () => {
    populateZoneDropdown();
    const z = allZones.find((x) => x.zone_id === zoneSel.value);
    if (z) {
      latIn.value = String(z.lat_0_deg);
      lonIn.value = String(z.lon_0_deg);
    }
    runSpcsCalc();
  });
  searchIn.addEventListener("input", () => populateZoneDropdown());

  const updateHeightVisibility = () => {
    const isOrtho = heightTypeSel.value === "Orthometric";
    wrapGeoid.style.display = isOrtho ? "flex" : "none";
    lblHPrimary.textContent = isOrtho ? "Orthometric Height H (m)" : "Ellipsoidal Height h (m)";
  };
  heightTypeSel.addEventListener("change", () => {
    updateHeightVisibility();
    runSpcsCalc();
  });
  updateHeightVisibility();

  const setText = (id: string, val: string) => {
    const el = document.getElementById(id);
    if (el) el.textContent = val;
  };

  function runSpcsCalc() {
    spcsErrEl.classList.add("hidden");
    spcsErrEl.textContent = "";

    const zoneId = zoneSel.value;
    if (!zoneId) return;
    const lat = Number(latIn.value);
    const lon = Number(lonIn.value);
    const rawEpoch = epochIn.value.trim();
    const epoch = rawEpoch === "" ? undefined : Number(rawEpoch);
    const unit = unitSel.value as LinearUnitName;

    const href =
      heightTypeSel.value === "Orthometric"
        ? ({
            type: "Orthometric",
            h_ortho_meters: Number(hValIn.value),
            geoid_undulation_n_meters: Number(geoidNIn.value),
          } as const)
        : ({
            type: "Ellipsoidal",
            h_meters: Number(hValIn.value),
          } as const);

    try {
      const fwd: ProjectedCoordinate2022 = engine.projectForward(zoneId, lat, lon, epoch, unit);
      const csf: CombinedScaleReport2022 = computeCombinedScale2022(
        engine,
        zoneId,
        lat,
        lon,
        epoch,
        href
      );
      const pivotN = fwd.northing_meters + Number(pivotDnIn.value);
      const pivotE = fwd.easting_meters + Number(pivotDeIn.value);
      const gnd = gridToGroundAboutPivot(
        fwd.northing_meters,
        fwd.easting_meters,
        pivotN,
        pivotE,
        csf.combined_scale_factor
      );

      setText("spcs-table-ver", `953 Zones · ${fwd.parameter_table_version}`);
      setText("spcs-status-badge", fwd.nsrs_status);
      setText("out-trf", `${fwd.trf} (${zoneId})`);
      setText("out-epoch", fwd.epoch.toFixed(2));
      setText("out-easting", `${fwd.easting.toFixed(4)} (${unit})`);
      setText("out-northing", `${fwd.northing.toFixed(4)} (${unit})`);
      setText("out-k", fwd.point_scale_k.toFixed(10));
      setText("out-conv", fwd.convergence_deg.toFixed(8));
      setText("out-rg", `${csf.gaussian_radius_m.toFixed(3)} m`);
      setText("out-ef", csf.elevation_factor.toFixed(10));
      setText("out-csf", csf.combined_scale_factor.toFixed(10));
      setText("out-ppm", `${csf.linear_distortion_ppm.toFixed(3)} ppm`);
      setText("out-gnd-n", `${gnd.northing.toFixed(4)} m`);
      setText("out-gnd-e", `${gnd.easting.toFixed(4)} m`);
      setText("spcs-legal-notice", fwd.legal_notice);
    } catch (err: unknown) {
      const e = err as { name?: string; code?: string; message?: string };
      const code = e.code || e.name || "Error";
      spcsErrEl.textContent = `[${code}] ${e.message || String(err)}`;
      spcsErrEl.classList.remove("hidden");
    }
  }

  document.getElementById("btn-spcs-run")?.addEventListener("click", runSpcsCalc);
  zoneSel.addEventListener("change", () => {
    const z = allZones.find((x) => x.zone_id === zoneSel.value);
    if (z) {
      latIn.value = String(z.lat_0_deg);
      lonIn.value = String(z.lon_0_deg);
    }
    for (const ch of quickChips) {
      ch.classList.toggle("active", ch.dataset.quickZone === zoneSel.value);
    }
    runSpcsCalc();
  });
  unitSel.addEventListener("change", runSpcsCalc);
  document.getElementById("btn-demo-usft")?.addEventListener("click", () => {
    unitSel.value = "UsSurveyFoot";
    if (!epochIn.value.trim()) epochIn.value = "2020.00";
    runSpcsCalc();
  });
  document.getElementById("btn-demo-epoch")?.addEventListener("click", () => {
    unitSel.value = "Meter";
    epochIn.value = "";
    runSpcsCalc();
  });

  runSpcsCalc();

  // --- Tab 2: LandXML 1.2 Alignment Sandbox ---
  const xmlErrEl = document.getElementById("xml-error") as HTMLDivElement;
  const svgPlan = document.getElementById("svg-plan") as unknown as SVGSVGElement;
  const svgProf = document.getElementById("svg-profile") as unknown as SVGSVGElement;
  const staIn = document.getElementById("align-sta") as HTMLInputElement;
  const offIn = document.getElementById("align-off") as HTMLInputElement;
  const nIn = document.getElementById("align-n") as HTMLInputElement;
  const eIn = document.getElementById("align-e") as HTMLInputElement;

  let planBounds = { minE: 0, maxE: 1, minN: 0, maxN: 1, scale: 1, padX: 30, padY: 30 };

  function renderPlots(highlight?: {
    qn: number;
    qe: number;
    cn: number;
    ce: number;
    sta: number;
    elev: number | null;
  }) {
    const summary = alignment.summary() as AlignmentSummary;
    setText(
      "xml-summary",
      `Loaded: ${summary.name} [${summary.linear_unit}] (${summary.sta_start.toFixed(1)} → ${summary.sta_end.toFixed(1)})`
    );
    setText("xml-elem-count", `${summary.elements.length} elements`);
    setText("xml-prof-range", `${summary.sta_start.toFixed(1)} – ${summary.sta_end.toFixed(1)}`);

    const pts = alignment.sampleCorridor(10.0) as SamplePoint[];
    if (pts.length === 0) return;

    let minN = Infinity;
    let maxN = -Infinity;
    let minE = Infinity;
    let maxE = -Infinity;
    for (const p of pts) {
      if (p.northing < minN) minN = p.northing;
      if (p.northing > maxN) maxN = p.northing;
      if (p.easting < minE) minE = p.easting;
      if (p.easting > maxE) maxE = p.easting;
    }
    if (highlight) {
      minN = Math.min(minN, highlight.qn, highlight.cn);
      maxN = Math.max(maxN, highlight.qn, highlight.cn);
      minE = Math.min(minE, highlight.qe, highlight.ce);
      maxE = Math.max(maxE, highlight.qe, highlight.ce);
    }

    const w = 640;
    const h = 340;
    const pad = 34;
    const spanE = Math.max(maxE - minE, 1);
    const spanN = Math.max(maxN - minN, 1);
    const scale = Math.min((w - 2 * pad) / spanE, (h - 2 * pad) / spanN);
    const offX = (w - spanE * scale) / 2;
    const offY = (h - spanN * scale) / 2;
    planBounds = { minE, maxE, minN, maxN, scale, padX: offX, padY: offY };

    const toSvg = (n: number, e: number) => ({
      x: offX + (e - minE) * scale,
      y: h - offY - (n - minN) * scale,
    });

    const colorForKind = (kind: string) =>
      kind === "Curve" ? "#1F7A53" : kind === "Spiral" ? "#92400E" : "#163829";

    const ns = "http://www.w3.org/2000/svg";
    svgPlan.innerHTML = "";
    for (const el of summary.elements) {
      const segPts = pts.filter(
        (p) => p.internal_station >= el.start_sta - 10 && p.internal_station <= el.end_sta + 10
      );
      if (segPts.length < 2) continue;
      const poly = document.createElementNS(ns, "polyline");
      poly.setAttribute("fill", "none");
      poly.setAttribute("stroke", colorForKind(el.kind));
      poly.setAttribute("stroke-width", "3");
      poly.setAttribute(
        "points",
        segPts
          .map((p) => {
            const c = toSvg(p.northing, p.easting);
            return `${c.x.toFixed(1)},${c.y.toFixed(1)}`;
          })
          .join(" ")
      );
      svgPlan.appendChild(poly);
    }

    if (highlight) {
      const q = toSvg(highlight.qn, highlight.qe);
      const c = toSvg(highlight.cn, highlight.ce);
      const line = document.createElementNS(ns, "line");
      line.setAttribute("x1", c.x.toFixed(1));
      line.setAttribute("y1", c.y.toFixed(1));
      line.setAttribute("x2", q.x.toFixed(1));
      line.setAttribute("y2", q.y.toFixed(1));
      line.setAttribute("stroke", "#991B1B");
      line.setAttribute("stroke-width", "2");
      line.setAttribute("stroke-dasharray", "4 3");
      svgPlan.appendChild(line);

      const dot = document.createElementNS(ns, "circle");
      dot.setAttribute("cx", q.x.toFixed(1));
      dot.setAttribute("cy", q.y.toFixed(1));
      dot.setAttribute("r", "5");
      dot.setAttribute("fill", "#991B1B");
      svgPlan.appendChild(dot);
    }

    svgProf.innerHTML = "";
    const zPts = pts.filter((p) => p.design_elevation !== null);
    if (zPts.length >= 2) {
      let minZ = Infinity;
      let maxZ = -Infinity;
      for (const p of zPts) {
        const z = p.design_elevation!;
        if (z < minZ) minZ = z;
        if (z > maxZ) maxZ = z;
      }
      const pw = 640;
      const ph = 240;
      const ppad = 28;
      const spanS = Math.max(summary.length, 1);
      const spanZ = Math.max(maxZ - minZ, 1);
      const pToSvg = (s: number, z: number) => ({
        x: ppad + ((s - summary.sta_start) / spanS) * (pw - 2 * ppad),
        y: ph - ppad - ((z - minZ) / spanZ) * (ph - 2 * ppad),
      });

      const polyZ = document.createElementNS(ns, "polyline");
      polyZ.setAttribute("fill", "none");
      polyZ.setAttribute("stroke", "#163829");
      polyZ.setAttribute("stroke-width", "2.5");
      polyZ.setAttribute(
        "points",
        zPts
          .map((p) => {
            const c = pToSvg(p.internal_station, p.design_elevation!);
            return `${c.x.toFixed(1)},${c.y.toFixed(1)}`;
          })
          .join(" ")
      );
      svgProf.appendChild(polyZ);

      if (highlight && highlight.elev !== null) {
        const cur = pToSvg(highlight.sta, highlight.elev);
        const dot = document.createElementNS(ns, "circle");
        dot.setAttribute("cx", cur.x.toFixed(1));
        dot.setAttribute("cy", cur.y.toFixed(1));
        dot.setAttribute("r", "5");
        dot.setAttribute("fill", "#991B1B");
        svgProf.appendChild(dot);
      }
    }
  }

  function runAlignForward() {
    xmlErrEl.classList.add("hidden");
    try {
      const sta = Number(staIn.value);
      const off = Number(offIn.value);
      const pt = alignment.stationOffsetToNe(sta, off);
      const cl = alignment.stationOffsetToNe(sta, 0);
      nIn.value = pt.northing.toFixed(4);
      eIn.value = pt.easting.toFixed(4);
      setText("a-int-sta", `${pt.internal_station.toFixed(4)}`);
      setText("a-disp-sta", `${pt.displayed_station.toFixed(4)} (Reg ${pt.region_index})`);
      setText("a-off", `${pt.signed_offset.toFixed(4)}`);
      setText("a-n", `${pt.northing.toFixed(4)}`);
      setText("a-e", `${pt.easting.toFixed(4)}`);
      setText(
        "a-z",
        pt.design_elevation !== null
          ? `${pt.design_elevation.toFixed(4)} (${((pt.instantaneous_grade ?? 0) * 100).toFixed(3)}%)`
          : "No vertical profile"
      );
      renderPlots({
        qn: pt.northing,
        qe: pt.easting,
        cn: cl.northing,
        ce: cl.easting,
        sta: pt.internal_station,
        elev: pt.design_elevation,
      });
    } catch (err: unknown) {
      const e = err as { code?: string; message?: string };
      xmlErrEl.textContent = `[${e.code || "Error"}] ${e.message || String(err)}`;
      xmlErrEl.classList.remove("hidden");
    }
  }

  function runAlignInverse() {
    xmlErrEl.classList.add("hidden");
    try {
      const qn = Number(nIn.value);
      const qe = Number(eIn.value);
      const res = alignment.neToStationOffset(qn, qe);
      staIn.value = res.internal_station.toFixed(4);
      offIn.value = res.signed_offset.toFixed(4);
      setText("a-int-sta", `${res.internal_station.toFixed(4)} (${res.element_kind})`);
      setText("a-disp-sta", `${res.displayed_station.toFixed(4)} (Reg ${res.region_index})`);
      setText("a-off", `${res.signed_offset.toFixed(4)}`);
      setText("a-n", `${res.closest_northing.toFixed(4)} (CL)`);
      setText("a-e", `${res.closest_easting.toFixed(4)} (CL)`);
      setText(
        "a-z",
        res.design_elevation !== null
          ? `${res.design_elevation.toFixed(4)} (${((res.instantaneous_grade ?? 0) * 100).toFixed(3)}%)`
          : "No vertical profile"
      );
      renderPlots({
        qn,
        qe,
        cn: res.closest_northing,
        ce: res.closest_easting,
        sta: res.internal_station,
        elev: res.design_elevation,
      });
    } catch (err: unknown) {
      const e = err as { code?: string; message?: string };
      xmlErrEl.textContent = `[${e.code || "Error"}] ${e.message || String(err)}`;
      xmlErrEl.classList.remove("hidden");
    }
  }

  svgPlan.addEventListener("click", (ev) => {
    const rect = svgPlan.getBoundingClientRect();
    const sx = ((ev.clientX - rect.left) / rect.width) * 640;
    const sy = ((ev.clientY - rect.top) / rect.height) * 340;
    const e = planBounds.minE + (sx - planBounds.padX) / planBounds.scale;
    const n = planBounds.minN + (340 - planBounds.padY - sy) / planBounds.scale;
    nIn.value = n.toFixed(4);
    eIn.value = e.toFixed(4);
    runAlignInverse();
  });

  document.getElementById("btn-align-fwd")?.addEventListener("click", runAlignForward);
  document.getElementById("btn-align-inv")?.addEventListener("click", runAlignInverse);

  const loadLocalXmlText = (text: string) => {
    xmlErrEl.classList.add("hidden");
    try {
      alignment = LandXmlAlignment.fromXml(text);
      const s = alignment.summary() as AlignmentSummary;
      staIn.value = (s.sta_start + s.length * 0.25).toFixed(2);
      offIn.value = "10.0";
      runAlignForward();
    } catch (err: unknown) {
      const e = err as { code?: string; message?: string };
      xmlErrEl.textContent = `[${e.code || "XmlParseError"}] ${e.message || String(err)}`;
      xmlErrEl.classList.remove("hidden");
    }
  };

  const pasteIn = document.getElementById("xml-paste-input") as HTMLTextAreaElement | null;
  const fileIn = document.getElementById("xml-file-input") as HTMLInputElement;

  const readLocalXmlFile = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => loadLocalXmlText(String(reader.result || ""));
    reader.onerror = () => {
      xmlErrEl.textContent = `[FileReadError] Could not read local file "${file.name}".`;
      xmlErrEl.classList.remove("hidden");
    };
    reader.readAsText(file);
  };

  document.getElementById("btn-reset-xml")?.addEventListener("click", () => {
    fileIn.value = "";
    if (pasteIn) pasteIn.value = "";
    loadLocalXmlText(sampleXml);
  });

  fileIn.addEventListener("change", () => {
    const f = fileIn.files?.[0];
    if (!f) return;
    readLocalXmlFile(f);
    fileIn.value = "";
  });

  document.getElementById("btn-parse-paste")?.addEventListener("click", () => {
    const raw = pasteIn?.value.trim() || "";
    if (!raw) {
      xmlErrEl.textContent = "[XmlInputError] Paste LandXML 1.2 contents before parsing.";
      xmlErrEl.classList.remove("hidden");
      return;
    }
    loadLocalXmlText(raw);
  });

  pasteIn?.addEventListener("paste", () => {
    window.setTimeout(() => {
      const raw = pasteIn.value.trim();
      if (raw) loadLocalXmlText(raw);
    }, 0);
  });

  const dropzone = document.getElementById("xml-dropzone") as HTMLDivElement;
  dropzone.addEventListener("dragover", (e) => {
    e.preventDefault();
    dropzone.classList.add("dragover");
  });
  dropzone.addEventListener("dragleave", () => dropzone.classList.remove("dragover"));
  dropzone.addEventListener("drop", (e) => {
    e.preventDefault();
    dropzone.classList.remove("dragover");
    const f = e.dataTransfer?.files?.[0];
    if (!f) return;
    readLocalXmlFile(f);
  });

  runAlignForward();

  // --- Tab 3: Commercial OEM Licensing (Annual-only) & Unchecked Clickwrap Gate ---
  const selectedPlan = "annual";

  const companyIn = document.getElementById("oem-company") as HTMLInputElement;
  const emailIn = document.getElementById("oem-email") as HTMLInputElement;
  const appIn = document.getElementById("oem-app") as HTMLInputElement;
  const clickwrapIn = document.getElementById("oem-clickwrap") as HTMLInputElement;
  const submitBtn = document.getElementById("oem-submit") as HTMLButtonElement;
  const oemStatusEl = document.getElementById("oem-status") as HTMLDivElement;
  const cutoverBannerEl = document.getElementById("oem-cutover-banner") as HTMLDivElement;

  // Enforce strictly unchecked clickwrap state on initial render
  clickwrapIn.checked = false;
  const syncSubmitState = () => {
    const valid =
      clickwrapIn.checked &&
      companyIn.value.trim().length > 0 &&
      appIn.value.trim().length > 0 &&
      emailIn.value.includes("@") &&
      emailIn.value.trim().length > 3;
    submitBtn.disabled = !valid;
  };
  for (const el of [companyIn, emailIn, appIn, clickwrapIn]) {
    el.addEventListener("input", syncSubmitState);
    el.addEventListener("change", syncSubmitState);
  }
  syncSubmitState();

  document.getElementById("oem-form")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!clickwrapIn.checked) return;
    cutoverBannerEl.classList.add("hidden");
    oemStatusEl.classList.remove("hidden");
    oemStatusEl.textContent = "Creating Sage Umbrella LLC Stripe OEM checkout session...";

    try {
      const resp = await fetch(`${WORKER_API_BASE}/api/civil-coords/checkout`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          plan: selectedPlan,
          company_name: companyIn.value.trim(),
          app_name: appIn.value.trim(),
          email: emailIn.value.trim(),
          clickwrap_accepted: true,
          clickwrap_version: "2026-12-v1",
        }),
      });
      const data = await resp.json();
      if (resp.status === 503 && data.error === "BillingCutoverPendingError") {
        oemStatusEl.classList.add("hidden");
        cutoverBannerEl.classList.remove("hidden");
        return;
      }
      if (!resp.ok) {
        throw new Error(data.error || `HTTP ${resp.status}`);
      }
      if (data.checkout_url) {
        window.location.href = data.checkout_url;
      } else {
        oemStatusEl.textContent = JSON.stringify(data);
      }
    } catch (err: unknown) {
      oemStatusEl.textContent = `Checkout request failed: ${(err as Error).message}`;
    }
  });

  // Offline Ed25519 license verifier (pinned production key by default)
  const pinnedPubHex = bytesToHex(sageUmbrellaProdOemPubkey());
  const licTokenIn = document.getElementById("lic-token") as HTMLTextAreaElement;
  const licPubIn = document.getElementById("lic-pubkey") as HTMLInputElement;
  const licOut = document.getElementById("lic-result") as HTMLPreElement;
  licPubIn.value = pinnedPubHex;

  const verifyCurrentLicense = () => {
    const token = licTokenIn.value.trim();
    const pubHex = licPubIn.value.trim();
    const nowUnixSecs = Math.floor(Date.now() / 1000);
    try {
      const claims =
        !pubHex || pubHex.toLowerCase() === pinnedPubHex
          ? verifyOemLicense(token, nowUnixSecs)
          : verifyOemLicenseWithPubkey(token, pubHex, nowUnixSecs);
      licOut.textContent = `VERIFIED OFFLINE (Ed25519):\n${JSON.stringify(claims, null, 2)}`;
    } catch (err: unknown) {
      const e = err as { code?: string; message?: string };
      licOut.textContent = `VERIFICATION FAILED [${e.code || "LicenseVerificationError"}]: ${e.message || String(err)}`;
    }
  };
  document.getElementById("btn-verify-lic")?.addEventListener("click", verifyCurrentLicense);

  // Handle Stripe checkout return
  const params = new URLSearchParams(window.location.search);
  if (params.get("checkout") === "success" && params.get("session_id")) {
    activateTab("licensing");
    const sid = params.get("session_id")!;
    oemStatusEl.classList.remove("hidden");
    oemStatusEl.textContent = `Checkout completed (${sid}). Fetching stateless Ed25519 OEM certificate...`;
    try {
      const r = await fetch(
        `${WORKER_API_BASE}/api/civil-coords/certificate?session_id=${encodeURIComponent(sid)}`
      );
      const data = await r.json();
      if (r.ok && data.certificate) {
        licTokenIn.value = data.certificate;
        if (data.public_key_hex) {
          licPubIn.value = data.public_key_hex;
        }
        verifyCurrentLicense();
        oemStatusEl.textContent = `Issued & verified stateless Ed25519 certificate for ${data.claims?.company_name || "Licensee"}.`;
      } else {
        oemStatusEl.textContent = data.error || "Certificate retrieval pending payment confirmation.";
      }
    } catch (err: unknown) {
      oemStatusEl.textContent = `Could not reach certificate endpoint: ${(err as Error).message}`;
    }
  }
}

bootstrap().catch((err) => {
  console.error("Failed to initialize civil-coords WASM playground:", err);
});
