#!/usr/bin/env node
/**
 * Offline Ed25519 production OEM signing seed manager for `civil-coords` (Sage Umbrella LLC).
 *
 * Modes:
 *   --mint-prod-local [--force]  Generate 32-byte random Ed25519 seed in ~/.config/sage-umbrella/,
 *                                write 0600 seed.hex + pkcs8.b64, update SAGE_UMBRELLA_PROD_OEM_PUBKEY
 *                                in crates/civil-geodesy/src/license.rs, and print public metadata.
 *   --check                      Verify local seed matches pinned pubkey, permissions are 0700/0600,
 *                                git-tracked files contain zero secrets, and compiled WASM verifies
 *                                an ephemeral WebCrypto-signed token end-to-end.
 *
 * SECURITY: Never prints or commits private seed material.
 */

import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const LICENSE_RS_PATH = path.join(REPO_ROOT, "crates", "civil-geodesy", "src", "license.rs");
const WASM_NODE_ENTRY = path.join(REPO_ROOT, "bindings", "wasm", "pkg-node", "civil_coords.js");

const CONFIG_DIR = path.join(os.homedir(), ".config", "sage-umbrella");
const SEED_HEX_PATH = path.join(CONFIG_DIR, "civil-coords-ed25519.seed.hex");
const PKCS8_B64_PATH = path.join(CONFIG_DIR, "civil-coords-ed25519.pkcs8.b64");

// Exact RFC 8410 Ed25519 PKCS#8 v1 DER header used in workers/stripe-oem-checkout/src/index.ts
const PKCS8_ED25519_PREFIX = Buffer.from([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06,
  0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
]);

// Retired Phase 1/2 orphan pubkey with no backing private key; must never remain pinned.
const RETIRED_ORPHAN_PUBKEY_HEX =
  "a83db39d743b351a4e1249c59c8f0504d789742cedde89cc9d00e02f322768b0";

function usage() {
  console.error("Usage: node scripts/rotate-ed25519-key.mjs (--mint-prod-local [--force] | --check)");
  process.exit(2);
}

function base64UrlEncode(buf) {
  return Buffer.from(buf).toString("base64url");
}

function formatOctalMode(stat) {
  return `0${(stat.mode & 0o777).toString(8).padStart(3, "0")}`;
}

function computeKeyIdSha256(pubBytes) {
  const sha256Full = crypto.createHash("sha256").update(pubBytes).digest("hex");
  return {
    keyId: sha256Full.slice(0, 16),
    sha256Full,
  };
}

function parseRustPubkeyBytes(licenseSource) {
  const match = licenseSource.match(
    /pub const SAGE_UMBRELLA_PROD_OEM_PUBKEY:\s*\[u8;\s*32\]\s*=\s*\[([\s\S]*?)\];/
  );
  if (!match) {
    throw new Error(`Could not locate SAGE_UMBRELLA_PROD_OEM_PUBKEY in ${LICENSE_RS_PATH}`);
  }
  const tokens = match[1].match(/0x[0-9a-fA-F]{1,2}|\b\d+\b/g) || [];
  if (tokens.length !== 32) {
    throw new Error(
      `Expected 32 byte literals in SAGE_UMBRELLA_PROD_OEM_PUBKEY, found ${tokens.length}`
    );
  }
  return Buffer.from(tokens.map((t) => Number(t)));
}

function formatRustPubkeyBlock(pubBytes, sha256Full) {
  const hexBytes = Array.from(pubBytes, (b) => `0x${b.toString(16).padStart(2, "0")}`);
  const row1 = hexBytes.slice(0, 16).join(", ");
  const row2 = hexBytes.slice(16, 32).join(", ");
  return [
    "/// Pinned Sage Umbrella LLC production Ed25519 verifying key (`32 bytes`).",
    "/// Tokens signed by development or test keys MUST NOT verify against this key.",
    `/// Public Key SHA-256 Fingerprint: \`${sha256Full}\``,
    "pub const SAGE_UMBRELLA_PROD_OEM_PUBKEY: [u8; 32] = [",
    `    ${row1},`,
    `    ${row2},`,
    "];",
  ].join("\n");
}

function updateRustPubkey(pubBytes, sha256Full) {
  const src = fs.readFileSync(LICENSE_RS_PATH, "utf8");
  const pattern =
    /(?:\/\/\/[^\n]*\n)*pub const SAGE_UMBRELLA_PROD_OEM_PUBKEY:\s*\[u8;\s*32\]\s*=\s*\[[\s\S]*?\];/;
  if (!pattern.test(src)) {
    throw new Error(`Failed to match SAGE_UMBRELLA_PROD_OEM_PUBKEY declaration in ${LICENSE_RS_PATH}`);
  }
  const updated = src.replace(pattern, formatRustPubkeyBlock(pubBytes, sha256Full));
  fs.writeFileSync(LICENSE_RS_PATH, updated, "utf8");
}

async function derivePubkeyFromSeed(seedBytes) {
  if (seedBytes.length !== 32) {
    throw new Error(`Ed25519 seed must be 32 bytes, got ${seedBytes.length}`);
  }
  const pkcs8Der = Buffer.concat([PKCS8_ED25519_PREFIX, seedBytes]);

  // 1. Node OpenSSL derivation
  const nodePriv = crypto.createPrivateKey({ key: pkcs8Der, format: "der", type: "pkcs8" });
  const nodePub = crypto.createPublicKey(nodePriv);
  const nodeJwk = nodePub.export({ format: "jwk" });
  if (!nodeJwk.x) {
    throw new Error("Node OpenSSL failed to export Ed25519 public JWK");
  }
  const nodePubBytes = Buffer.from(nodeJwk.x, "base64url");

  // 2. WebCrypto derivation matching workers/stripe-oem-checkout/src/index.ts
  const subtleKey = await crypto.webcrypto.subtle.importKey(
    "pkcs8",
    pkcs8Der,
    { name: "Ed25519" },
    true,
    ["sign"]
  );
  const subtleJwk = await crypto.webcrypto.subtle.exportKey("jwk", subtleKey);
  if (!subtleJwk.x) {
    throw new Error("WebCrypto subtle failed to export Ed25519 JWK");
  }
  const subtlePubBytes = Buffer.from(subtleJwk.x, "base64url");

  if (!nodePubBytes.equals(subtlePubBytes) || subtlePubBytes.length !== 32) {
    throw new Error("Ed25519 OpenSSL vs WebCrypto public key derivation mismatch");
  }

  return {
    pkcs8Der,
    pubBytes: subtlePubBytes,
    subtleKey,
  };
}

function scanRepoForSecrets(forbiddenLiterals) {
  const rawList = execFileSync("git", ["ls-files", "-z"], { cwd: REPO_ROOT });
  const files = rawList
    .toString("utf8")
    .split("\0")
    .filter(Boolean);

  const findings = [];
  const staticRegexes = [
    {
      label: "PEM private key header",
      re: new RegExp("-----BEGIN [A-Z0-9 ]*PRI" + "VATE KEY-----"),
    },
    {
      label: "PKCS#8 Ed25519 base64 prefix",
      re: new RegExp("MC4CAQAwBQYD" + "K2VwBCIEI"),
    },
    {
      label: "Live Stripe secret key",
      re: new RegExp("(?:sk|rk)_li" + "ve_[A-Za-z0-9]{16,}"),
    },
  ];

  for (const rel of files) {
    const abs = path.join(REPO_ROOT, rel);
    const stat = fs.lstatSync(abs);
    if (!stat.isFile() || stat.size > 2 * 1024 * 1024) continue;
    const buf = fs.readFileSync(abs);
    if (buf.includes(0)) continue; // skip binary assets
    const text = buf.toString("utf8");

    for (const secret of forbiddenLiterals) {
      if (secret && text.toLowerCase().includes(secret.toLowerCase())) {
        findings.push(`${rel}: matched local production private secret literal`);
      }
    }
    for (const { label, re } of staticRegexes) {
      if (re.test(text)) {
        findings.push(`${rel}: matched ${label}`);
      }
    }
  }

  return { scannedFiles: files.length, findings };
}

async function mintProdLocal(force) {
  if (fs.existsSync(SEED_HEX_PATH) && !force) {
    throw new Error(
      `Refusing to overwrite existing seed at ${SEED_HEX_PATH}. Pass --force for an intentional key rotation.`
    );
  }

  fs.mkdirSync(CONFIG_DIR, { recursive: true, mode: 0o700 });
  fs.chmodSync(CONFIG_DIR, 0o700);

  const seedBytes = crypto.randomBytes(32);
  const seedHex = seedBytes.toString("hex");
  const { pkcs8Der, pubBytes } = await derivePubkeyFromSeed(seedBytes);
  const pkcs8B64 = pkcs8Der.toString("base64");

  fs.writeFileSync(SEED_HEX_PATH, `${seedHex}\n`, { mode: 0o600 });
  fs.chmodSync(SEED_HEX_PATH, 0o600);
  fs.writeFileSync(PKCS8_B64_PATH, `${pkcs8B64}\n`, { mode: 0o600 });
  fs.chmodSync(PKCS8_B64_PATH, 0o600);

  const pubHex = pubBytes.toString("hex");
  if (pubHex === RETIRED_ORPHAN_PUBKEY_HEX) {
    throw new Error("Derived key unexpectedly collided with retired orphan key");
  }
  const { keyId, sha256Full } = computeKeyIdSha256(pubBytes);
  updateRustPubkey(pubBytes, sha256Full);

  const dirMode = formatOctalMode(fs.statSync(CONFIG_DIR));
  const seedMode = formatOctalMode(fs.statSync(SEED_HEX_PATH));
  const pkcs8Mode = formatOctalMode(fs.statSync(PKCS8_B64_PATH));

  console.log(
    JSON.stringify(
      {
        action: "mint-prod-local",
        status: "OK",
        config_dir: CONFIG_DIR,
        config_dir_mode: dirMode,
        seed_hex_path: SEED_HEX_PATH,
        seed_hex_mode: seedMode,
        pkcs8_b64_path: PKCS8_B64_PATH,
        pkcs8_b64_mode: pkcs8Mode,
        rust_pubkey_file: path.relative(REPO_ROOT, LICENSE_RS_PATH),
        public_key_hex: pubHex,
        key_id: keyId,
        key_id_sha256: sha256Full,
      },
      null,
      2
    )
  );
}

async function checkProdKey() {
  const licenseSrc = fs.readFileSync(LICENSE_RS_PATH, "utf8");
  const rustPubBytes = parseRustPubkeyBytes(licenseSrc);
  const rustPubHex = rustPubBytes.toString("hex");

  if (rustPubHex === RETIRED_ORPHAN_PUBKEY_HEX) {
    throw new Error("SAGE_UMBRELLA_PROD_OEM_PUBKEY is still set to the retired orphan key");
  }
  if (rustPubHex === "0".repeat(64)) {
    throw new Error("SAGE_UMBRELLA_PROD_OEM_PUBKEY cannot be all-zero");
  }

  // Validate SPKI / Ed25519 curve point
  const SPKI_ED25519_PREFIX = Buffer.from("302a300506032b6570032100", "hex");
  crypto.createPublicKey({
    key: Buffer.concat([SPKI_ED25519_PREFIX, rustPubBytes]),
    format: "der",
    type: "spki",
  });

  const dirStat = fs.statSync(CONFIG_DIR);
  const dirMode = formatOctalMode(dirStat);
  if (dirMode !== "0700") {
    throw new Error(`Expected ${CONFIG_DIR} mode 0700, found ${dirMode}`);
  }

  const seedStat = fs.statSync(SEED_HEX_PATH);
  const seedMode = formatOctalMode(seedStat);
  if (seedMode !== "0600") {
    throw new Error(`Expected ${SEED_HEX_PATH} mode 0600, found ${seedMode}`);
  }

  const seedHex = fs.readFileSync(SEED_HEX_PATH, "utf8").trim().toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(seedHex)) {
    throw new Error(`${SEED_HEX_PATH} must contain exactly 64 hex characters`);
  }
  const seedBytes = Buffer.from(seedHex, "hex");
  const { pkcs8Der, pubBytes, subtleKey } = await derivePubkeyFromSeed(seedBytes);
  if (!pubBytes.equals(rustPubBytes)) {
    throw new Error(
      `Public key mismatch: local seed derives ${pubBytes.toString("hex")}, Rust pins ${rustPubHex}`
    );
  }

  let pkcs8B64Trimmed = "";
  let pkcs8Mode = null;
  if (fs.existsSync(PKCS8_B64_PATH)) {
    pkcs8Mode = formatOctalMode(fs.statSync(PKCS8_B64_PATH));
    if (pkcs8Mode !== "0600") {
      throw new Error(`Expected ${PKCS8_B64_PATH} mode 0600, found ${pkcs8Mode}`);
    }
    pkcs8B64Trimmed = fs.readFileSync(PKCS8_B64_PATH, "utf8").trim();
    const expectedB64 = pkcs8Der.toString("base64");
    if (pkcs8B64Trimmed !== expectedB64) {
      throw new Error(`${PKCS8_B64_PATH} does not match PKCS#8 wrapping of ${SEED_HEX_PATH}`);
    }
  }

  // Secret scan across all git-tracked files
  const scan = scanRepoForSecrets([seedHex, pkcs8B64Trimmed]);
  if (scan.findings.length > 0) {
    throw new Error(`Secret scan failed:\n${scan.findings.join("\n")}`);
  }

  // Cross-verify compiled WASM if present
  let wasmCrossCheck = "skipped_pkg_node_not_built";
  if (fs.existsSync(WASM_NODE_ENTRY)) {
    const wasm = await import(pathToFileURL(WASM_NODE_ENTRY).href);
    const wasmPubHex = Buffer.from(wasm.sageUmbrellaProdOemPubkey()).toString("hex");
    if (wasmPubHex !== rustPubHex) {
      throw new Error(
        `Compiled WASM pubkey (${wasmPubHex}) does not match Rust source (${rustPubHex}); run bindings/wasm build`
      );
    }

    const nowSec = Math.floor(Date.now() / 1000);
    const formatUtc = (s) => new Date(s * 1000).toISOString().replace(/\.\d{3}Z$/, "Z");
    const claims = {
      issuer: "Sage Umbrella LLC",
      sdk: "spcs2022_civil_sdk",
      company_name: "Rotate Check Verification",
      licensed_app_name: "SelfCheck",
      plan: "annual",
      session_id: "cs_check_self_verify",
      issued_at: formatUtc(nowSec - 60),
      expires_at: formatUtc(nowSec + 86400),
      terms: "AS_IS_NO_PLS_PE_STAMP_12MO_FEE_CAP",
    };
    const payloadB64 = base64UrlEncode(Buffer.from(JSON.stringify(claims), "utf8"));
    const signingInput = `CIVIL-OEM-v1.${payloadB64}`;
    const sigBuf = await crypto.webcrypto.subtle.sign(
      "Ed25519",
      subtleKey,
      new TextEncoder().encode(signingInput)
    );
    const token = `${signingInput}.${base64UrlEncode(sigBuf)}`;
    const verified = wasm.verifyOemLicense(token, nowSec);
    if (verified.session_id !== "cs_check_self_verify" || verified.issuer !== "Sage Umbrella LLC") {
      throw new Error("WASM verifyOemLicense returned unexpected claims");
    }
    wasmCrossCheck = "verified_webcrypto_to_wasm_ed25519";
  }

  const { keyId, sha256Full } = computeKeyIdSha256(rustPubBytes);
  console.log(
    JSON.stringify(
      {
        action: "check",
        status: "OK",
        config_dir_mode: dirMode,
        seed_hex_path: SEED_HEX_PATH,
        seed_hex_mode: seedMode,
        pkcs8_b64_path: pkcs8Mode ? PKCS8_B64_PATH : null,
        pkcs8_b64_mode: pkcs8Mode,
        public_key_hex: rustPubHex,
        key_id: keyId,
        key_id_sha256: sha256Full,
        tracked_files_scanned: scan.scannedFiles,
        secret_scan: "clean_zero_findings",
        wasm_cross_check: wasmCrossCheck,
      },
      null,
      2
    )
  );
}

const args = new Set(process.argv.slice(2));
const doMint = args.has("--mint-prod-local");
const doCheck = args.has("--check");
const force = args.has("--force");

if (doMint === doCheck) {
  usage();
}

if (doMint) {
  await mintProdLocal(force);
} else {
  await checkProdKey();
}
