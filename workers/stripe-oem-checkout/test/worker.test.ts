import { afterEach, describe, expect, it, vi } from "vitest";
import worker, { mintOemCertificate, type Env } from "../src/index";
import {
  sageUmbrellaProdOemPubkey,
  verifyOemLicense,
  verifyOemLicenseWithPubkey,
} from "../../../bindings/wasm/pkg-node/civil_coords.js";

const TEST_SEED_HEX = "42".repeat(32);

function makeEnv(overrides: Partial<Env> = {}): Env {
  return {
    STRIPE_SECRET_KEY: "sk_test_sage_umbrella_mock",
    STRIPE_WEBHOOK_SECRET: "whsec_sage_umbrella_mock_secret",
    STRIPE_PRICE_ANNUAL_1800: "price_annual_1800",
    STRIPE_PRICE_MONTHLY_199: "price_monthly_199",
    OEM_ED25519_PRIVATE_SEED_HEX: TEST_SEED_HEX,
    BILLING_LIVE: "true",
    ANNUAL_BILLING_MODE: "subscription",
    ALLOW_DEV_CORS: "false",
    ...overrides,
  };
}

async function signStripeWebhook(
  rawBody: string,
  secret: string,
  timestampSec: number
): Promise<string> {
  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey(
    "raw",
    enc.encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"]
  );
  const sig = await crypto.subtle.sign("HMAC", key, enc.encode(`${timestampSec}.${rawBody}`));
  const mac = Array.from(new Uint8Array(sig))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
  return `t=${timestampSec},v1=${mac}`;
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("stripe-oem-checkout worker", () => {
  it("fails closed with HTTP 503 BillingCutoverPendingError when BILLING_LIVE is not true", async () => {
    const fetchSpy = vi.fn();
    vi.stubGlobal("fetch", fetchSpy);

    const res = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Origin: "https://sageumbrellallc.com",
        },
        body: JSON.stringify({
          plan: "annual",
          company_name: "Meridian Civil Inc.",
          app_name: "SurveyCAD",
          email: "ops@meridian.com",
          clickwrap_accepted: true,
        }),
      }),
      makeEnv({ BILLING_LIVE: "false" })
    );

    expect(res.status).toBe(503);
    const body = (await res.json()) as { error: string };
    expect(body.error).toBe("BillingCutoverPendingError");
    expect(res.headers.get("Access-Control-Allow-Origin")).toBe("https://sageumbrellallc.com");
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it("enforces strict CORS origin allowlisting and PUBLIC_SITE_ORIGIN override", async () => {
    const evilResp = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: { Origin: "https://evil.example" },
      }),
      makeEnv()
    );
    expect(evilResp.status).toBe(403);

    const localhostBlocked = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: { Origin: "http://localhost:5173" },
      }),
      makeEnv({ BILLING_LIVE: "false", ALLOW_DEV_CORS: "false" })
    );
    expect(localhostBlocked.status).toBe(403);

    const localhostAllowed = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "OPTIONS",
        headers: { Origin: "http://localhost:5173" },
      }),
      makeEnv({ ALLOW_DEV_CORS: "true" })
    );
    expect(localhostAllowed.status).toBe(204);
    expect(localhostAllowed.headers.get("Access-Control-Allow-Origin")).toBe(
      "http://localhost:5173"
    );

    const customOriginAllowed = await worker.fetch(
      new Request("https://civilcoords.dev/api/civil-coords/checkout", {
        method: "OPTIONS",
        headers: { Origin: "https://civilcoords.dev" },
      }),
      makeEnv({ PUBLIC_SITE_ORIGIN: "https://civilcoords.dev/" })
    );
    expect(customOriginAllowed.status).toBe(204);
    expect(customOriginAllowed.headers.get("Access-Control-Allow-Origin")).toBe(
      "https://civilcoords.dev"
    );
  });

  it("rejects HTTP 400 unless clickwrap_accepted === true and all required fields are present", async () => {
    const env = makeEnv();

    const r1 = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          plan: "annual",
          company_name: "Meridian Civil Inc.",
          app_name: "SurveyCAD",
          email: "ops@meridian.com",
          clickwrap_accepted: false,
        }),
      }),
      env
    );
    expect(r1.status).toBe(400);

    const r2 = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          plan: "annual",
          company_name: "",
          app_name: "SurveyCAD",
          email: "ops@meridian.com",
          clickwrap_accepted: true,
        }),
      }),
      env
    );
    expect(r2.status).toBe(400);
  });

  it("emits zero payment_intent_data keys in subscription mode and exact statement_descriptor_suffix in payment mode", async () => {
    const capturedBodies: URLSearchParams[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init?: RequestInit) => {
        capturedBodies.push(new URLSearchParams(String(init?.body || "")));
        return new Response(
          JSON.stringify({
            id: "cs_test_123",
            url: "https://checkout.stripe.com/c/pay/cs_test_123",
          }),
          { status: 200, headers: { "Content-Type": "application/json" } }
        );
      })
    );

    // 1. Subscription mode: ZERO payment_intent_data[*] keys
    const resSub = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "CF-Connecting-IP": "198.51.100.42",
        },
        body: JSON.stringify({
          plan: "monthly",
          company_name: "Meridian Civil Inc.",
          app_name: "SurveyCAD",
          email: "ops@meridian.com",
          clickwrap_accepted: true,
          clickwrap_version: "2026-12-v1",
        }),
      }),
      makeEnv()
    );
    expect(resSub.status).toBe(200);
    const subParams = capturedBodies[0];
    expect(subParams.get("mode")).toBe("subscription");
    expect(subParams.get("line_items[0][price]")).toBe("price_monthly_199");
    expect(subParams.get("branding_settings[display_name]")).toBe(
      "civil-coords SDK (Sage Umbrella LLC)"
    );
    expect(subParams.get("success_url")).toBe(
      "https://sageumbrellallc.com/sdk/civil-coords/?checkout=success&session_id={CHECKOUT_SESSION_ID}"
    );
    expect(subParams.get("metadata[app]")).toBe("spcs2022_civil_sdk");
    expect(subParams.get("subscription_data[metadata][app]")).toBe("spcs2022_civil_sdk");
    expect(subParams.get("metadata[client_ip_sha256]")).toMatch(/^[0-9a-f]{64}$/);
    expect(subParams.get("subscription_data[metadata][client_ip_sha256]")).toBe(
      subParams.get("metadata[client_ip_sha256]")
    );
    subParams.forEach((_val, key) => {
      expect(key.startsWith("payment_intent_data")).toBe(false);
    });

    // 2. One-time annual invoice payment mode
    const resPay = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/checkout", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          plan: "annual",
          billing_mode: "one_time",
          company_name: "Meridian Civil Inc.",
          app_name: "SurveyCAD",
          email: "ops@meridian.com",
          clickwrap_accepted: true,
          clickwrap_version: "2026-12-v1",
        }),
      }),
      makeEnv()
    );
    expect(resPay.status).toBe(200);
    const payParams = capturedBodies[1];
    expect(payParams.get("mode")).toBe("payment");
    expect(payParams.get("line_items[0][price]")).toBe("price_annual_1800");
    expect(payParams.get("payment_intent_data[statement_descriptor_suffix]")).toBe("CIVIL SDK");
    expect(payParams.get("payment_intent_data[metadata][app]")).toBe("spcs2022_civil_sdk");
    payParams.forEach((_val, key) => {
      expect(key.startsWith("subscription_data")).toBe(false);
    });
  });

  it("verifies Stripe webhook HMAC within 300s replay window and cross-verifies Ed25519 via WASM", async () => {
    const env = makeEnv();
    const nowSec = Math.floor(Date.now() / 1000);
    const payload = JSON.stringify({
      id: "evt_test_1",
      type: "checkout.session.completed",
      data: {
        object: {
          id: "cs_test_webhook_99",
          created: nowSec,
          payment_status: "paid",
          metadata: {
            app: "spcs2022_civil_sdk",
            company_name: "Sierra Roadway LLC",
            licensed_app_name: "TerrainPro",
            plan: "annual",
          },
        },
      },
    });

    const staleSig = await signStripeWebhook(payload, env.STRIPE_WEBHOOK_SECRET, nowSec - 301);
    const staleResp = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/webhook", {
        method: "POST",
        headers: { "Stripe-Signature": staleSig },
        body: payload,
      }),
      env
    );
    expect(staleResp.status).toBe(400);

    const badResp = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/webhook", {
        method: "POST",
        headers: { "Stripe-Signature": `t=${nowSec},v1=${"0".repeat(64)}` },
        body: payload,
      }),
      env
    );
    expect(badResp.status).toBe(400);

    const goodSig = await signStripeWebhook(payload, env.STRIPE_WEBHOOK_SECRET, nowSec);
    const goodResp = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/webhook", {
        method: "POST",
        headers: { "Stripe-Signature": goodSig },
        body: payload,
      }),
      env
    );
    expect(goodResp.status).toBe(200);
    const issued = (await goodResp.json()) as {
      received: boolean;
      certificate: string;
      public_key_hex: string;
    };
    expect(issued.received).toBe(true);
    expect(issued.certificate.startsWith("CIVIL-OEM-v1.")).toBe(true);

    // Cross-verify against explicit test pubkey via Rust WASM ed25519-dalek
    const verifiedClaims = verifyOemLicenseWithPubkey(
      issued.certificate,
      issued.public_key_hex,
      nowSec + 60
    );
    expect(verifiedClaims.issuer).toBe("Sage Umbrella LLC");
    expect(verifiedClaims.sdk).toBe("spcs2022_civil_sdk");
    expect(verifiedClaims.company_name).toBe("Sierra Roadway LLC");

    // Must NOT spoof pinned production verifying key
    expect(() => verifyOemLicense(issued.certificate, nowSec + 60)).toThrow(
      /LicenseVerificationError/
    );
  });

  it("retrieves paid session via /certificate and rejects upload routes with 404", async () => {
    const createdSec = 1796240000;
    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        new Response(
          JSON.stringify({
            id: "cs_test_cert_77",
            created: createdSec,
            payment_status: "paid",
            metadata: {
              app: "spcs2022_civil_sdk",
              company_name: "Cascadia Surveying Co.",
              licensed_app_name: "AlignEngine",
              plan: "annual",
            },
          }),
          { status: 200, headers: { "Content-Type": "application/json" } }
        )
      )
    );

    const resp = await worker.fetch(
      new Request(
        "https://sageumbrellallc.com/api/civil-coords/certificate?session_id=cs_test_cert_77",
        { headers: { Origin: "https://sageumbrellallc.com" } }
      ),
      makeEnv()
    );
    expect(resp.status).toBe(200);
    const data = (await resp.json()) as {
      certificate: string;
      public_key_hex: string;
    };
    const claims = verifyOemLicenseWithPubkey(
      data.certificate,
      data.public_key_hex,
      createdSec + 60
    );
    expect(claims.session_id).toBe("cs_test_cert_77");

    const uploadResp = await worker.fetch(
      new Request("https://sageumbrellallc.com/api/civil-coords/upload-landxml", {
        method: "POST",
        body: "<LandXML/>",
      }),
      makeEnv()
    );
    expect(uploadResp.status).toBe(404);
  });

  it("cross-verifies mintOemCertificate 64-char hex seed tokens against crates/civil-geodesy WASM and guards non-orphan prod pubkey", async () => {
    const pinnedHex = Array.from(sageUmbrellaProdOemPubkey())
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
    expect(pinnedHex).toMatch(/^[0-9a-f]{64}$/);
    expect(pinnedHex).not.toBe("0".repeat(64));
    expect(pinnedHex).not.toBe(
      "a83db39d743b351a4e1249c59c8f0504d789742cedde89cc9d00e02f322768b0"
    );

    const syntheticHexSeed =
      "000102030405060708090a0b0c0d0e0f" + "101112131415161718191a1b1c1d1e1f";
    const createdSec = 1796240000;
    const issued = await mintOemCertificate(
      {
        id: "cs_cross_verify_hex64",
        created: createdSec,
        metadata: {
          app: "spcs2022_civil_sdk",
          company_name: "CrossVerify Engineering LLC",
          licensed_app_name: "ParcelCAD",
          plan: "annual",
        },
      },
      syntheticHexSeed
    );

    // Worker minting -> WASM (crates/civil-geodesy/src/license.rs) verification
    const claims = verifyOemLicenseWithPubkey(
      issued.certificate,
      issued.public_key_hex,
      createdSec + 60
    );
    expect(claims.session_id).toBe("cs_cross_verify_hex64");
    expect(claims.company_name).toBe("CrossVerify Engineering LLC");
    expect(claims.licensed_app_name).toBe("ParcelCAD");

    // Must not validate under pinned production key
    expect(() => verifyOemLicense(issued.certificate, createdSec + 60)).toThrow(
      /LicenseVerificationError/
    );
  });
});
