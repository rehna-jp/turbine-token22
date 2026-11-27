use anchor_lang::prelude::*;

#[account]
pub struct RemittanceState {
    pub authority: Pubkey,
}
