# Commercial OEM License Agreement (`civil-coords` SDK)

**Licensor / Owner:** Sage Umbrella LLC  
**Covered Software:** `civil-coords` workspace (`civil-geodesy`, `landxml-align`, `civil-coords`, `civil_coords`, and included documentation/bindings)  
**Clickwrap Version:** `2026-12-v1`

---

## 1. Dual-Licensing Election & Commercial Grant

The `civil-coords` software ecosystem is dual-licensed:

1. **Open-Source License (`AGPL-3.0-only`)**: Available under the GNU Affero General Public License Version 3 ([LICENSE-AGPLv3](./LICENSE-AGPLv3)) for open-source projects that comply with all copyleft and network-interaction source disclosure requirements.
2. **Commercial OEM License (This Agreement)**: Required for integrating, embedding, linking, distributing, or deploying any portion of the Covered Software inside a closed-source, proprietary, or commercial application or hosted service without AGPL-3.0 source-disclosure obligations.

Subject to Licensee's active subscription or paid Commercial OEM term and acceptance of these terms, **Sage Umbrella LLC** grants Licensee a non-exclusive, non-transferable, non-sublicensable license to embed and distribute the Covered Software strictly within the single designated commercial application (`licensed_app_name`) identified in Licensee's issued `CIVIL-OEM-v1` Ed25519 OEM certificate.

### Commercial OEM Pricing
- **Annual Plan:** **$1,800 USD / year** per closed-source commercial application.
- **Monthly Plan:** **$199 USD / month** per closed-source commercial application.

Each distinct closed-source application or product requires its own Commercial OEM License and corresponding stateless Ed25519 certificate (`CIVIL-OEM-v1.<payload>.<signature>`), verifiable completely offline via `civil_geodesy::license::verify_oem_license` with zero network telemetry.

---

## 2. NOAA NGS Modernized NSRS Pre-Final Beta Disclosure

NOAA National Geodetic Survey (`NGS`) modernized NSRS terrestrial reference frames (`NATRF2022`, `PATRF2022`, `CATRF2022`, `MATRF2022`) and `SPCS2022` zone parameters remain in pre-final public beta (`NGS_BETA_PRE_FINAL`) ahead of formal FGDC federal ratification expected in 2027. Every `2022`-frame coordinate or scale report emitted by this SDK carries mandatory `nsrs_status`, `parameter_table_version`, and `legal_notice` fields. Licensee is solely responsible for validating regulatory applicability before production use.

---

## 3. Professional Surveying / Engineering Disclaimer ("AS IS")

THE COVERED SOFTWARE IS OWNED BY **SAGE UMBRELLA LLC** AND PROVIDES MATHEMATICAL COORDINATE AND GEOMETRY PRIMITIVES **"AS IS"**, WITHOUT WARRANTY OF ANY KIND.

1. **NO PLS / PE REVIEW, SEAL, OR STAMP:** THE COVERED SOFTWARE DOES **NOT** CONSTITUTE A LICENSED PROFESSIONAL LAND SURVEYOR (`PLS`) OR PROFESSIONAL ENGINEER (`PE`) REVIEW, SEAL, STAMP, CERTIFICATION, OR LEGAL BOUNDARY DETERMINATION.
2. **NO IMPLIED WARRANTIES:** SAGE UMBRELLA LLC EXPRESSLY DISCLAIMS ALL WARRANTIES, EXPRESS, IMPLIED, OR STATUTORY, INCLUDING WITHOUT LIMITATION ANY IMPLIED WARRANTIES OF MERCHANTABILITY, TITLE, NON-INFRINGEMENT, ACCURACY, OR FITNESS FOR A PARTICULAR PURPOSE, INCLUDING PHYSICAL EXCAVATION, EARTHWORK GRADING, UTILITY LOCATING, STRUCTURAL LAYOUT, OR CONSTRUCTION STAKING.
3. **INDEPENDENT VERIFICATION REQUIRED:** ALL MATHEMATICAL OUTPUTS MUST BE INDEPENDENTLY CHECKED AND APPROVED BY QUALIFIED, STATE-LICENSED PROFESSIONALS BEFORE ANY FIELD CONSTRUCTION, BOUNDARY MONUMENTATION, OR INFRASTRUCTURE WORK.

---

## 4. Limitation of Liability

TO THE MAXIMUM EXTENT PERMITTED BY APPLICABLE LAW, IN NO EVENT SHALL **SAGE UMBRELLA LLC** OR ITS MEMBERS, OFFICERS, OR CONTRIBUTORS BE LIABLE FOR ANY INDIRECT, INCIDENTAL, SPECIAL, CONSEQUENTIAL, EXEMPLARY, OR PUNITIVE DAMAGES (INCLUDING PROPERTY DAMAGE, CONSTRUCTION REWORK, UTILITY STRIKES, PROJECT DELAY, OR LOST PROFITS).

**LIABILITY CAP:** SAGE UMBRELLA LLC'S TOTAL CUMULATIVE DIRECT LIABILITY UNDER THIS AGREEMENT FOR ALL CLAIMS ARISING OUT OF OR RELATED TO THE COVERED SOFTWARE SHALL NOT EXCEED THE TRAILING TWELVE (12) MONTHS OF COMMERCIAL OEM LICENSE FEES ACTUALLY PAID BY LICENSEE TO SAGE UMBRELLA LLC FOR THE SPECIFIC COVERED APPLICATION.

---

## 5. Mandatory Individual Binding Arbitration & Class Action Waiver

ANY DISPUTE, CLAIM, OR CONTROVERSY ARISING OUT OF OR RELATING TO THIS AGREEMENT OR THE COVERED SOFTWARE SHALL BE RESOLVED EXCLUSIVELY BY FINAL AND BINDING INDIVIDUAL ARBITRATION ADMINISTERED UNDER THE COMMERCIAL ARBITRATION RULES OF THE AMERICAN ARBITRATION ASSOCIATION (AAA). **LICENSEE AND SAGE UMBRELLA LLC WAIVE ANY RIGHT TO PARTICIPATE IN A CLASS ACTION, COLLECTIVE ACTION, PRIVATE ATTORNEY GENERAL ACTION, OR JURY TRIAL.**

---

## 6. Governing Law & Contact

This Agreement is governed by the laws of the State of Delaware, excluding conflict-of-laws principles, except to the extent preempted by the Federal Arbitration Act.

Commercial OEM inquiries & license checkout: `https://sageumbrellallc.com/sdk/civil-coords/` (`Sage Umbrella LLC`).
