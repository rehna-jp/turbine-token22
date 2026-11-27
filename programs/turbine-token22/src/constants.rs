use anchor_lang::prelude::*;
// ── Transfer Fee ──────────────────────────────────────────────────────────────
// Fees are expressed in "basis points" (bps). 1 bps = 0.01%.
// So 50 bps = 0.5% fee on every transfer.
#[constant]
pub const TRANSFER_FEE_BASIS_POINTS: u16 = 50;   // 0.50%

// The maximum fee charged on any single transfer, denominated in the smallest
// unit of your token (like lamports for SOL). Set to u64::MAX to mean "no cap."
// Here we cap at 5_000 (token units) so very large transfers aren't penalized
// disproportionately.
#[constant]
pub const MAX_FEE: u64 = 5_000;
// ── Mint Decimals ─────────────────────────────────────────────────────────────
// 6 decimals = like USDC. 1 token = 1_000_000 raw units.
#[constant]
pub const MINT_DECIMALS: u8 = 6;
// ── Seeds (for PDA derivation, if needed later) ───────────────────────────────
#[constant]
pub const MINT_SEED: &[u8] = b"remittance-mint";