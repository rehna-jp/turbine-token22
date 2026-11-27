use solana_instruction::Instruction;
use solana_pubkey::Pubkey;
use spl_token_2022::{
    extension::{
        transfer_fee::{instruction::transfer_checked_with_fee, TransferFeeConfig},
        BaseStateWithExtensions, StateWithExtensions,
    },
    state::Mint,
};

pub fn get_transfer_fee(
    mint_data: &[u8],
    epoch: u64,
    amount: u64,
) -> Result<u64, Box<dyn std::error::Error>> {
    let mint_state = StateWithExtensions::<Mint>::unpack(mint_data)?;
    let fee_config = mint_state.get_extension::<TransferFeeConfig>()?;
    let fee = fee_config
        .calculate_epoch_fee(epoch, amount)
        .ok_or("fee calculation overflow")?;
    Ok(fee)
}

pub fn build_transfer_ix(
    source: &Pubkey,
    mint: &Pubkey,
    destination: &Pubkey,
    authority: &Pubkey,
    amount: u64,
    decimals: u8,
    fee: u64,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    let ix = transfer_checked_with_fee(
        &spl_token_2022::id(),
        source,
        mint,
        destination,
        authority,
        &[],
        amount,
        decimals,
        fee,
    )?;
    Ok(ix)
}
