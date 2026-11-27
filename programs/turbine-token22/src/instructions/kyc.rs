use solana_instruction::Instruction;
use solana_pubkey::Pubkey;
use spl_token_2022::instruction::{freeze_account, thaw_account};

pub fn build_thaw_account_ix(
    account: &Pubkey,
    mint: &Pubkey,
    freeze_authority: &Pubkey,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    let ix = thaw_account(
        &spl_token_2022::id(),
        account,
        mint,
        freeze_authority,
        &[],
    )?;
    Ok(ix)
}

pub fn build_freeze_account_ix(
    account: &Pubkey,
    mint: &Pubkey,
    freeze_authority: &Pubkey,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    let ix = freeze_account(
        &spl_token_2022::id(),
        account,
        mint,
        freeze_authority,
        &[],
    )?;
    Ok(ix)
}
