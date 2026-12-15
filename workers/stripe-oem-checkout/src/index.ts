/// <reference types="@cloudflare/workers-types" />

/**
 * civil-coords SDK (Sage Umbrella LLC) — Stripe Commercial OEM Checkout &
 * Stateless Ed25519 Certificate Issuer.
 *
 * Strictly billing & stateless license issuance ONLY; zero CAD/LandXML upload endpoints.
 * Fails closed (`503 BillingCutoverPendingError`) unless `env.BILLING_LIVE === "true"`.
 */

export interface Env {
  STRIPE_SECRET_KEY: string;
  STRIPE_WEBHOOK_SECRET: string;
  STRIPE_PRICE_ANNUAL_1800: string;
  STRIPE_PRICE_MONTHLY_199: string;
  OEM_ED25519_PRIVATE_SEED_HEX: string;
  BILLING_LIVE?: string;
  ANNUAL_BILLING_MODE?: "subscription" | "payment";
  ALLOW_DEV_CORS?: string;
  PUBLIC_SITE_ORIGIN?: string;
}

export interface CheckoutRequestBody {
  plan?: string;
  company_name?: string;
  app_name?: string;
  email?: string;
  clickwrap_accepted?: boolean;
  clickwrap_version?: string;
  billing_mode?: "subscription" | "one_time";
}

export interface OemLicenseClaims {
  issuer: "Sage Umbrella LLC";
  sdk: "spcs2022_civil_sdk";
  company_name: string;
  licensed_app_name: string;
  plan: "annual" | "monthly";
  session_id: string;
  issued_at: string;
  expires_at: string;
  terms: "AS_IS_NO_PLS_PE_STAMP_12MO_FEE_CAP";
}

const STRIPE_API_BASE = "https://api.stripe.com/v1";
const STRIPE_TIMESTAMP_TOLERANCE_SEC = 300;
const DEFAULT_PUBLIC_SITE_ORIGIN = "https://sageumbrellallc.com";
const DEV_ALLOWED_ORIGIN = "http://localhost:5173";
const PKCS8_ED25519_PREFIX = new Uint8Array([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06,
  0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
]);

function getPublicSiteOrigin(env: Env): string {
  const configured = env.PUBLIC_SITE_ORIGIN?.trim();
  return (configured || DEFAULT_PUBLIC_SITE_ORIGIN).replace(/\/+$/, "");
}

function resolveAllowedOrigin(origin: string | null, env: Env): { allowed: boolean; headerOrigin: string | null } {
  if (!origin) {
    return { allowed: true, headerOrigin: null };
  }
  if (origin === getPublicSiteOrigin(env)) {
    return { allowed: true, headerOrigin: origin };
  }
  if (env.ALLOW_DEV_CORS === "true" && origin === DEV_ALLOWED_ORIGIN) {
    return { allowed: true, headerOrigin: origin };
  }
  return { allowed: false, headerOrigin: null };
}

function jsonResponse(body: unknown, status = 200, corsOrigin: string | null = null): Response {
  const headers: Record<string, string> = {
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
    Vary: "Origin",
  };
  if (corsOrigin) {
    headers["Access-Control-Allow-Origin"] = corsOrigin;
  }
  return new Response(JSON.stringify(body), { status, headers });
}

function hexToBytes(hexStr: string): Uint8Array {
  const clean = hexStr.trim().toLowerCase();
  if (!/^[0-9a-f]+$/.test(clean) || clean.length % 2 !== 0) {
    throw new Error("Invalid hex encoding");
  }
  const out = new Uint8Array(clean.length / 2);
  for (let i = 0; i < out.length; i++) {
    out[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

function base64UrlEncode(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function base64UrlDecode(b64u: string): Uint8Array {
  const pad = b64u.length % 4 === 0 ? "" : "=".repeat(4 - (b64u.length % 4));
  const b64 = b64u.replace(/-/g, "+").replace(/_/g, "/") + pad;
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

function timingSafeEqualAscii(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  }
  return diff === 0;
}

async function sha256Hex(input: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(input));
  return bytesToHex(new Uint8Array(digest));
}

async function hmacSha256Hex(secret: string, message: string): Promise<string> {
  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey(
    "raw",
    enc.encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"]
  );
  const sig = await crypto.subtle.sign("HMAC", key, enc.encode(message));
  return bytesToHex(new Uint8Array(sig));
}

export async function verifyStripeSignature(
  rawBody: string,
  sigHeader: string | null,
  webhookSecret: string,
  nowSec = Math.floor(Date.now() / 1000)
): Promise<{ ok: boolean; reason?: string }> {
  if (!sigHeader || !webhookSecret) {
    return { ok: false, reason: "missing_signature" };
  }
  let timestamp: number | null = null;
  const v1Sigs: string[] = [];

  for (const part of sigHeader.split(",")) {
    const idx = part.indexOf("=");
    if (idx <= 0) continue;
    const k = part.slice(0, idx).trim();
    const v = part.slice(idx + 1).trim();
    if (k === "t") {
      const parsed = Number(v);
      if (Number.isFinite(parsed) && parsed > 0) {
        timestamp = Math.floor(parsed);
      }
    } else if (k === "v1" && /^[a-fA-F0-9]{64}$/.test(v)) {
      v1Sigs.push(v.toLowerCase());
    }
  }

  if (timestamp === null || v1Sigs.length === 0) {
    return { ok: false, reason: "malformed_signature" };
  }
  if (Math.abs(nowSec - timestamp) > STRIPE_TIMESTAMP_TOLERANCE_SEC) {
    return { ok: false, reason: "timestamp_out_of_range" };
  }

  const expected = (await hmacSha256Hex(webhookSecret, `${timestamp}.${rawBody}`)).toLowerCase();
  const matched = v1Sigs.some((sig) => timingSafeEqualAscii(sig, expected));
  return matched ? { ok: true } : { ok: false, reason: "signature_mismatch" };
}

async function importEd25519Keys(seedHex: string): Promise<{
  privateKey: CryptoKey;
  publicKeyHex: string;
}> {
  const seed = hexToBytes(seedHex);
  if (seed.length !== 32) {
    throw new Error("OEM_ED25519_PRIVATE_SEED_HEX must be 32 bytes (64 hex chars)");
  }
  const pkcs8 = new Uint8Array(PKCS8_ED25519_PREFIX.length + seed.length);
  pkcs8.set(PKCS8_ED25519_PREFIX, 0);
  pkcs8.set(seed, PKCS8_ED25519_PREFIX.length);

  const privateKey = await crypto.subtle.importKey(
    "pkcs8",
    pkcs8,
    { name: "Ed25519" },
    true,
    ["sign"]
  );
  const jwk = (await crypto.subtle.exportKey("jwk", privateKey)) as JsonWebKey;
  if (!jwk.x) {
    throw new Error("Failed to derive Ed25519 public key from private key JWK");
  }
  const pubRaw = base64UrlDecode(jwk.x);
  return { privateKey, publicKeyHex: bytesToHex(pubRaw) };
}

function formatUtcIsoNoMillis(epochSec: number): string {
  return new Date(epochSec * 1000).toISOString().replace(/\.\d{3}Z$/, "Z");
}

export async function mintOemCertificate(
  session: {
    id: string;
    created?: number;
    metadata?: Record<string, string>;
  },
  seedHex: string
): Promise<{ certificate: string; public_key_hex: string; claims: OemLicenseClaims }> {
  const md = session.metadata || {};
  if (md.app !== "spcs2022_civil_sdk") {
    throw new Error("Session metadata.app does not match spcs2022_civil_sdk");
  }
  const plan = md.plan === "monthly" ? "monthly" : "annual";
  const createdSec =
    typeof session.created === "number" && session.created > 0
      ? Math.floor(session.created)
      : Math.floor(Date.now() / 1000);
  const ttlDays = plan === "annual" ? 365 : 31;

  const claims: OemLicenseClaims = {
    issuer: "Sage Umbrella LLC",
    sdk: "spcs2022_civil_sdk",
    company_name: (md.company_name || "").trim(),
    licensed_app_name: (md.licensed_app_name || "").trim(),
    plan,
    session_id: session.id,
    issued_at: formatUtcIsoNoMillis(createdSec),
    expires_at: formatUtcIsoNoMillis(createdSec + ttlDays * 86400),
    terms: "AS_IS_NO_PLS_PE_STAMP_12MO_FEE_CAP",
  };

  if (!claims.company_name || !claims.licensed_app_name) {
    throw new Error("Session metadata missing company_name or licensed_app_name");
  }

  const enc = new TextEncoder();
  const payloadB64 = base64UrlEncode(enc.encode(JSON.stringify(claims)));
  const signingInput = `CIVIL-OEM-v1.${payloadB64}`;

  const { privateKey, publicKeyHex } = await importEd25519Keys(seedHex);
  const sigBuf = await crypto.subtle.sign("Ed25519", privateKey, enc.encode(signingInput));
  const sigB64 = base64UrlEncode(new Uint8Array(sigBuf));

  return {
    certificate: `${signingInput}.${sigB64}`,
    public_key_hex: publicKeyHex,
    claims,
  };
}

async function handleCheckout(
  request: Request,
  env: Env,
  corsOrigin: string | null
): Promise<Response> {
  // Fail closed unless explicitly enabled after billing cutover
  if (env.BILLING_LIVE !== "true") {
    return jsonResponse(
      {
        error: "BillingCutoverPendingError",
        message:
          "Self-serve Commercial OEM checkout is temporarily offline during Sage Umbrella LLC billing cutover.",
      },
      503,
      corsOrigin
    );
  }

  let body: CheckoutRequestBody;
  try {
    body = (await request.json()) as CheckoutRequestBody;
  } catch {
    return jsonResponse({ error: "Invalid JSON request body" }, 400, corsOrigin);
  }

  if (body.clickwrap_accepted !== true) {
    return jsonResponse(
      { error: "Mandatory Sage Umbrella LLC clickwrap disclaimer must be explicitly accepted" },
      400,
      corsOrigin
    );
  }

  const companyName = typeof body.company_name === "string" ? body.company_name.trim() : "";
  const appName = typeof body.app_name === "string" ? body.app_name.trim() : "";
  const email = typeof body.email === "string" ? body.email.trim() : "";
  const plan = body.plan === "annual" || body.plan === "monthly" ? body.plan : null;

  if (!companyName || !appName || !email || !email.includes("@") || !plan) {
    return jsonResponse(
      {
        error:
          "Missing or invalid required fields: plan (annual|monthly), company_name, app_name, email",
      },
      400,
      corsOrigin
    );
  }

  const priceId =
    plan === "annual" ? env.STRIPE_PRICE_ANNUAL_1800 : env.STRIPE_PRICE_MONTHLY_199;
  const billingMode: "subscription" | "payment" =
    plan === "annual" && (body.billing_mode === "one_time" || env.ANNUAL_BILLING_MODE === "payment")
      ? "payment"
      : "subscription";

  const acceptedAt = new Date().toISOString();
  const clickwrapVersion =
    typeof body.clickwrap_version === "string" && body.clickwrap_version.trim()
      ? body.clickwrap_version.trim()
      : "2026-12-v1";
  const rawIp =
    request.headers.get("CF-Connecting-IP") ||
    request.headers.get("X-Forwarded-For")?.split(",")[0]?.trim() ||
    "0.0.0.0";
  const clientIpSha256 = await sha256Hex(rawIp);

  const siteOrigin = getPublicSiteOrigin(env);
  const form = new URLSearchParams();
  form.set("mode", billingMode);
  form.set("customer_email", email);
  form.set("line_items[0][price]", priceId);
  form.set("line_items[0][quantity]", "1");
  form.set("branding_settings[display_name]", "civil-coords SDK (Sage Umbrella LLC)");
  form.set(
    "success_url",
    `${siteOrigin}/sdk/civil-coords/?checkout=success&session_id={CHECKOUT_SESSION_ID}`
  );
  form.set("cancel_url", `${siteOrigin}/sdk/civil-coords/?checkout=cancelled`);

  form.set("metadata[app]", "spcs2022_civil_sdk");
  form.set("metadata[company_name]", companyName);
  form.set("metadata[licensed_app_name]", appName);
  form.set("metadata[plan]", plan);
  form.set("metadata[clickwrap_accepted_at]", acceptedAt);
  form.set("metadata[clickwrap_version]", clickwrapVersion);
  form.set("metadata[client_ip_sha256]", clientIpSha256);

  if (billingMode === "subscription") {
    form.set("subscription_data[metadata][app]", "spcs2022_civil_sdk");
    form.set("subscription_data[metadata][company_name]", companyName);
    form.set("subscription_data[metadata][licensed_app_name]", appName);
    form.set("subscription_data[metadata][plan]", plan);
    form.set("subscription_data[metadata][clickwrap_accepted_at]", acceptedAt);
    form.set("subscription_data[metadata][clickwrap_version]", clickwrapVersion);
    form.set("subscription_data[metadata][client_ip_sha256]", clientIpSha256);
    form.set("subscription_data[description]", "Sage Umbrella LLC civil-coords OEM License (CIVIL SDK)");
  } else {
    form.set("payment_intent_data[statement_descriptor_suffix]", "CIVIL SDK");
    form.set("payment_intent_data[metadata][app]", "spcs2022_civil_sdk");
    form.set("payment_intent_data[metadata][company_name]", companyName);
    form.set("payment_intent_data[metadata][licensed_app_name]", appName);
    form.set("invoice_creation[enabled]", "true");
  }

  const stripeResp = await fetch(`${STRIPE_API_BASE}/checkout/sessions`, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${env.STRIPE_SECRET_KEY}`,
      "Content-Type": "application/x-www-form-urlencoded",
    },
    body: form.toString(),
  });

  const stripeData = (await stripeResp.json()) as {
    id?: string;
    url?: string;
    error?: { message?: string };
  };
  if (!stripeResp.ok || !stripeData.url) {
    return jsonResponse(
      { error: stripeData.error?.message || "Stripe Checkout Session creation failed" },
      502,
      corsOrigin
    );
  }

  return jsonResponse(
    {
      session_id: stripeData.id,
      checkout_url: stripeData.url,
      mode: billingMode,
    },
    200,
    corsOrigin
  );
}

async function handleWebhook(request: Request, env: Env): Promise<Response> {
  const rawBody = await request.text();
  const sigHeader = request.headers.get("Stripe-Signature");
  const verified = await verifyStripeSignature(rawBody, sigHeader, env.STRIPE_WEBHOOK_SECRET);
  if (!verified.ok) {
    return jsonResponse({ error: "Invalid Stripe webhook signature", reason: verified.reason }, 400);
  }

  let event: {
    type?: string;
    data?: {
      object?: {
        id?: string;
        created?: number;
        payment_status?: string;
        metadata?: Record<string, string>;
      };
    };
  };
  try {
    event = JSON.parse(rawBody);
  } catch {
    return jsonResponse({ error: "Malformed webhook JSON" }, 400);
  }

  if (event.type === "checkout.session.completed") {
    const obj = event.data?.object;
    if (obj?.id && obj.metadata?.app === "spcs2022_civil_sdk") {
      const issued = await mintOemCertificate(
        { id: obj.id, created: obj.created, metadata: obj.metadata },
        env.OEM_ED25519_PRIVATE_SEED_HEX
      );
      return jsonResponse({ received: true, ...issued });
    }
  }

  return jsonResponse({ received: true, ignored: true });
}

async function handleCertificate(
  request: Request,
  env: Env,
  corsOrigin: string | null
): Promise<Response> {
  const url = new URL(request.url);
  const sessionId = (url.searchParams.get("session_id") || "").trim();
  if (!sessionId || !/^cs_[A-Za-z0-9_]+$/.test(sessionId)) {
    return jsonResponse(
      { error: "Valid Stripe Checkout session_id query parameter required" },
      400,
      corsOrigin
    );
  }

  const resp = await fetch(
    `${STRIPE_API_BASE}/checkout/sessions/${encodeURIComponent(sessionId)}`,
    {
      method: "GET",
      headers: {
        Authorization: `Bearer ${env.STRIPE_SECRET_KEY}`,
      },
    }
  );
  if (!resp.ok) {
    return jsonResponse({ error: "Failed to retrieve Stripe Checkout Session" }, 502, corsOrigin);
  }
  const session = (await resp.json()) as {
    id: string;
    created?: number;
    payment_status?: string;
    metadata?: Record<string, string>;
  };

  if (session.metadata?.app !== "spcs2022_civil_sdk") {
    return jsonResponse({ error: "Session does not belong to spcs2022_civil_sdk" }, 403, corsOrigin);
  }
  if (session.payment_status !== "paid") {
    return jsonResponse({ error: "Checkout session payment is not complete" }, 402, corsOrigin);
  }

  const issued = await mintOemCertificate(session, env.OEM_ED25519_PRIVATE_SEED_HEX);
  return jsonResponse(issued, 200, corsOrigin);
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const origin = request.headers.get("Origin");
    const cors = resolveAllowedOrigin(origin, env);

    // Webhook is server-to-server from Stripe (no browser Origin CORS needed)
    if (request.method === "POST" && url.pathname === "/api/civil-coords/webhook") {
      return handleWebhook(request, env);
    }

    if (!cors.allowed) {
      return jsonResponse(
        {
          error: "OriginNotAllowedError",
          message: "Origin not permitted by Sage Umbrella LLC civil-coords CORS policy.",
        },
        403
      );
    }

    if (request.method === "OPTIONS" && url.pathname.startsWith("/api/civil-coords/")) {
      const headers: Record<string, string> = {
        "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
        "Access-Control-Allow-Headers": "Content-Type",
        "Access-Control-Max-Age": "86400",
        Vary: "Origin",
      };
      if (cors.headerOrigin) {
        headers["Access-Control-Allow-Origin"] = cors.headerOrigin;
      }
      return new Response(null, { status: 204, headers });
    }

    if (request.method === "POST" && url.pathname === "/api/civil-coords/checkout") {
      return handleCheckout(request, env, cors.headerOrigin);
    }
    if (request.method === "GET" && url.pathname === "/api/civil-coords/certificate") {
      return handleCertificate(request, env, cors.headerOrigin);
    }
    return jsonResponse({ error: "Not Found" }, 404, cors.headerOrigin);
  },
};
