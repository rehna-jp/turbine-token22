use solana_instruction::Instruction;
use solana_pubkey::Pubkey;
use solana_system_interface::instruction::create_account;
use spl_token_2022::{
    extension::{
        confidential_transfer::instruction::initialize_mint as initialize_confidential_transfer_mint,
        confidential_transfer_fee::instruction::initialize_confidential_transfer_fee_config,
        default_account_state::instruction::initialize_default_account_state,
        metadata_pointer::instruction::initialize as initialize_metadata_pointer,
        transfer_fee::instruction::initialize_transfer_fee_config,
        ExtensionType,
    },
    instruction::{initialize_mint2, initialize_mint_close_authority, initialize_permanent_delegate},
    solana_zk_sdk::encryption::pod::elgamal::PodElGamalPubkey,
    state::{AccountState, Mint},
};

pub fn reissued_mint_extension_types() -> Vec<ExtensionType> {
    vec![
        ExtensionType::TransferFeeConfig,
        ExtensionType::MetadataPointer,
        ExtensionType::DefaultAccountState,
        ExtensionType::MintCloseAuthority,
        ExtensionType::PermanentDelegate,
        ExtensionType::ConfidentialTransferMint,
        ExtensionType::ConfidentialTransferFeeConfig,
    ]
}

pub fn calculate_reissued_mint_size() -> Result<usize, Box<dyn std::error::Error>> {
    let extensions = reissued_mint_extension_types();
    let space = ExtensionType::try_calculate_account_len::<Mint>(&extensions)?;
    Ok(space)
}

pub fn create_reissued_mint_instructions(
    payer: &Pubkey,
    mint: &Pubkey,
    mint_authority: &Pubkey,
    freeze_authority: &Pubkey,
    fee_authority: &Pubkey,
    close_authority: &Pubkey,
    permanent_delegate: &Pubkey,
    decimals: u8,
    fee_basis_points: u16,
    max_fee: u64,
    rent_lamports: u64,
    space: usize,
) -> Vec<Instruction> {
    let create_account_ix = create_account(
        payer,
        mint,
        rent_lamports,
        space as u64,
        &spl_token_2022::id(),
    );

    let init_transfer_fee_ix = initialize_transfer_fee_config(
        &spl_token_2022::id(),
        mint,
        Some(fee_authority),
        Some(fee_authority),
        fee_basis_points,
        max_fee,
    )
    .expect("transfer fee config ix");

    let init_metadata_pointer_ix = initialize_metadata_pointer(
        &spl_token_2022::id(),
        mint,
        Some(*mint_authority),
        Some(*mint),
    )
    .expect("metadata pointer ix");

    let init_default_state_ix = initialize_default_account_state(
        &spl_token_2022::id(),
        mint,
        &AccountState::Frozen,
    )
    .expect("default account state ix");

    let init_close_authority_ix = initialize_mint_close_authority(
        &spl_token_2022::id(),
        mint,
        Some(close_authority),
    )
    .expect("mint close authority ix");

    let init_permanent_delegate_ix = initialize_permanent_delegate(
        &spl_token_2022::id(),
        mint,
        permanent_delegate,
    )
    .expect("permanent delegate ix");

    // approve_policy = manual (auto_approve_new_accounts = false)
    let init_confidential_transfer_mint_ix = initialize_confidential_transfer_mint(
        &spl_token_2022::id(),
        mint,
        Some(*mint_authority),
        false, // manual approval policy
        None,
    )
    .expect("confidential transfer mint ix");

    let init_confidential_transfer_fee_ix = initialize_confidential_transfer_fee_config(
        &spl_token_2022::id(),
        mint,
        Some(*fee_authority),
        &PodElGamalPubkey::default(),
    )
    .expect("confidential transfer fee config ix");

    let init_mint_ix = initialize_mint2(
        &spl_token_2022::id(),
        mint,
        mint_authority,
        Some(freeze_authority),
        decimals,
    )
    .expect("initialize mint2 ix");

    vec![
        create_account_ix,
        init_transfer_fee_ix,
        init_metadata_pointer_ix,
        init_default_state_ix,
        init_close_authority_ix,
        init_permanent_delegate_ix,
        init_confidential_transfer_mint_ix,
        init_confidential_transfer_fee_ix,
        init_mint_ix,
    ]
}
