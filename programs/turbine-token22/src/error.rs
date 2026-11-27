use anchor_lang::prelude::*;

#[error_code]
pub enum ErrorCode {
    // Returned when you try to withdraw from a confidential account
    // before calling ApplyPendingBalance first
    #[msg("Must apply pending balance before withdrawing")]
    PendingBalanceNotApplied,

    // Returned when the fee calculation overflows (shouldn't happen
    // but good to guard against)
    #[msg("Fee calculation overflow")]
    FeeOverflow,

    // Returned when a non-authority tries to thaw/unfreeze an account
    #[msg("Only the freeze authority can thaw accounts")]
    Unauthorized,
}