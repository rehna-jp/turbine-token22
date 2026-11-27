use {
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
    spl_token_2022::{
        extension::{
            transfer_fee::TransferFeeConfig, BaseStateWithExtensions, ExtensionType,
            StateWithExtensions,
        },
        state::Mint,
    },
    turbine_token22::{constants::*, instructions::mint::*},
};

#[test]
fn test_create_stacked_mint() {
    let mut svm = LiteSVM::new();
    let payer = Keypair::new();
    let mint_keypair = Keypair::new();
    let mint_authority = Keypair::new();
    let freeze_authority = Keypair::new();
    let fee_authority = Keypair::new();
    let close_authority = Keypair::new();

    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();

    let extensions = vec![
        ExtensionType::TransferFeeConfig,
        ExtensionType::MetadataPointer,
        ExtensionType::DefaultAccountState,
        ExtensionType::MintCloseAuthority,
    ];
    let space = calculate_mint_size(&extensions).unwrap();
    let rent_lamports = svm.minimum_balance_for_rent_exemption(space);

    let ixs = create_stacked_mint_instructions(
        &payer.pubkey(),
        &mint_keypair.pubkey(),
        &mint_authority.pubkey(),
        &freeze_authority.pubkey(),
        &fee_authority.pubkey(),
        &close_authority.pubkey(),
        MINT_DECIMALS,
        TRANSFER_FEE_BASIS_POINTS,
        MAX_FEE,
        rent_lamports,
        space,
    );

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&ixs, Some(&payer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg),
        &[&payer, &mint_keypair],
    )
    .unwrap();

    let result = svm.send_transaction(tx);
    assert!(result.is_ok(), "mint creation failed: {:?}", result.err());

    let mint_account = svm.get_account(&mint_keypair.pubkey()).unwrap();
    let mint_state = StateWithExtensions::<Mint>::unpack(&mint_account.data).unwrap();

    assert!(mint_state.base.is_initialized);
    assert_eq!(mint_state.base.decimals, MINT_DECIMALS);

    let fee_config = mint_state.get_extension::<TransferFeeConfig>().unwrap();
    assert_eq!(
        u16::from(fee_config.newer_transfer_fee.transfer_fee_basis_points),
        TRANSFER_FEE_BASIS_POINTS
    );
    assert_eq!(
        u64::from(fee_config.newer_transfer_fee.maximum_fee),
        MAX_FEE
    );
    println!("✅ Task 1 & 3: Stacked mint created and verified via StateWithExtensions");
}
