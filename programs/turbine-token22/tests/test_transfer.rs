use {
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_signer::Signer,
    solana_system_interface::instruction::create_account,
    solana_transaction::versioned::VersionedTransaction,
    spl_token_2022::{
        extension::{ExtensionType, StateWithExtensions},
        instruction::{initialize_account3, mint_to},
        state::Account,
    },
    turbine_token22::{
        constants::*,
        instructions::{kyc::build_thaw_account_ix, mint::*, transfer::*},
    },
};

fn send_tx(
    svm: &mut LiteSVM,
    ixs: &[solana_instruction::Instruction],
    payer: &Keypair,
    signers: &[&Keypair],
) -> Result<(), Box<dyn std::error::Error>> {
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &blockhash);
    let mut all_signers = vec![payer];
    for s in signers {
        if s.pubkey() != payer.pubkey() {
            all_signers.push(s);
        }
    }
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &all_signers)?;
    svm.send_transaction(tx).map_err(|e| format!("{:?}", e))?;
    Ok(())
}

#[test]
fn test_transfer_with_dynamic_fee() {
    let mut svm = LiteSVM::new();
    let payer = Keypair::new();
    let mint_keypair = Keypair::new();
    let mint_authority = Keypair::new();
    let freeze_authority = Keypair::new();
    let fee_authority = Keypair::new();
    let close_authority = Keypair::new();

    let user_a = Keypair::new();
    let user_b = Keypair::new();
    let token_account_a = Keypair::new();
    let token_account_b = Keypair::new();

    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();

    // 1. Create stacked mint
    let extensions = vec![
        ExtensionType::TransferFeeConfig,
        ExtensionType::MetadataPointer,
        ExtensionType::DefaultAccountState,
        ExtensionType::MintCloseAuthority,
    ];
    let space = calculate_mint_size(&extensions).unwrap();
    let rent_lamports = svm.minimum_balance_for_rent_exemption(space);

    let mint_ixs = create_stacked_mint_instructions(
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
    send_tx(
        &mut svm,
        &mint_ixs,
        &payer,
        &[&mint_keypair],
    )
    .unwrap();

    // 2. Create token accounts for user_a and user_b
    let token_account_space = ExtensionType::try_calculate_account_len::<Account>(&[
        ExtensionType::TransferFeeAmount,
    ])
    .unwrap();
    let token_account_rent = svm.minimum_balance_for_rent_exemption(token_account_space);

    let create_a_ix = create_account(
        &payer.pubkey(),
        &token_account_a.pubkey(),
        token_account_rent,
        token_account_space as u64,
        &spl_token_2022::id(),
    );
    let init_a_ix = initialize_account3(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &user_a.pubkey(),
    )
    .unwrap();

    let create_b_ix = create_account(
        &payer.pubkey(),
        &token_account_b.pubkey(),
        token_account_rent,
        token_account_space as u64,
        &spl_token_2022::id(),
    );
    let init_b_ix = initialize_account3(
        &spl_token_2022::id(),
        &token_account_b.pubkey(),
        &mint_keypair.pubkey(),
        &user_b.pubkey(),
    )
    .unwrap();

    send_tx(
        &mut svm,
        &[create_a_ix, init_a_ix, create_b_ix, init_b_ix],
        &payer,
        &[&token_account_a, &token_account_b],
    )
    .unwrap();

    // 3. Thaw both accounts via KYC unfreeze
    let thaw_a = build_thaw_account_ix(
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &freeze_authority.pubkey(),
    )
    .unwrap();
    let thaw_b = build_thaw_account_ix(
        &token_account_b.pubkey(),
        &mint_keypair.pubkey(),
        &freeze_authority.pubkey(),
    )
    .unwrap();
    send_tx(&mut svm, &[thaw_a, thaw_b], &payer, &[&freeze_authority]).unwrap();

    // 4. Mint 1,000,000 units (1 RUSD) to user_a
    let mint_amount = 1_000_000u64;
    let mint_to_ix = mint_to(
        &spl_token_2022::id(),
        &mint_keypair.pubkey(),
        &token_account_a.pubkey(),
        &mint_authority.pubkey(),
        &[],
        mint_amount,
    )
    .unwrap();
    send_tx(&mut svm, &[mint_to_ix], &payer, &[&mint_authority]).unwrap();

    // 5. Calculate epoch fee dynamically using StateWithExtensions
    let mint_acc = svm.get_account(&mint_keypair.pubkey()).unwrap();
    let current_epoch = 0u64;
    let transfer_amount = 500_000u64; // 0.5 RUSD
    let fee = get_transfer_fee(&mint_acc.data, current_epoch, transfer_amount).unwrap();

    // 50 bps on 500_000 is 500_000 * 50 / 10_000 = 2,500 units
    assert_eq!(fee, 2_500);

    // 6. Execute transfer_checked_with_fee (Task 2)
    let transfer_ix = build_transfer_ix(
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &token_account_b.pubkey(),
        &user_a.pubkey(),
        transfer_amount,
        MINT_DECIMALS,
        fee,
    )
    .unwrap();

    send_tx(&mut svm, &[transfer_ix], &payer, &[&user_a]).unwrap();

    // 7. Verify balances via StateWithExtensions
    let b_acc = svm.get_account(&token_account_b.pubkey()).unwrap();
    let b_state = StateWithExtensions::<Account>::unpack(&b_acc.data).unwrap();
    // In transfer_checked_with_fee, the recipient receives transfer_amount - fee
    assert_eq!(b_state.base.amount, transfer_amount - fee);

    println!("✅ Tasks 2 & 3: transfer_checked_with_fee verified with dynamic fee calculation");
}
