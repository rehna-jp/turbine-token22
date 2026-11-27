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
        state::{Account, AccountState},
    },
    turbine_token22::{
        constants::*,
        instructions::{kyc::*, mint::*, transfer::*},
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
fn test_kyc_freeze_thaw_lifecycle() {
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

    // 1. Create stacked mint with DefaultAccountState::Frozen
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

    // 2. Create token accounts — they should automatically be Frozen
    let token_space = ExtensionType::try_calculate_account_len::<Account>(&[
        ExtensionType::TransferFeeAmount,
    ])
    .unwrap();
    let token_rent = svm.minimum_balance_for_rent_exemption(token_space);

    let create_a = create_account(
        &payer.pubkey(),
        &token_account_a.pubkey(),
        token_rent,
        token_space as u64,
        &spl_token_2022::id(),
    );
    let init_a = initialize_account3(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &user_a.pubkey(),
    )
    .unwrap();

    let create_b = create_account(
        &payer.pubkey(),
        &token_account_b.pubkey(),
        token_rent,
        token_space as u64,
        &spl_token_2022::id(),
    );
    let init_b = initialize_account3(
        &spl_token_2022::id(),
        &token_account_b.pubkey(),
        &mint_keypair.pubkey(),
        &user_b.pubkey(),
    )
    .unwrap();

    send_tx(
        &mut svm,
        &[create_a, init_a, create_b, init_b],
        &payer,
        &[&token_account_a, &token_account_b],
    )
    .unwrap();

    // Verify account A starts in Frozen state
    let acc_a = svm.get_account(&token_account_a.pubkey()).unwrap();
    let state_a = StateWithExtensions::<Account>::unpack(&acc_a.data).unwrap();
    assert_eq!(state_a.base.state, AccountState::Frozen);

    // 3. Minting to a frozen account must FAIL
    let mint_to_ix = mint_to(
        &spl_token_2022::id(),
        &mint_keypair.pubkey(),
        &token_account_a.pubkey(),
        &mint_authority.pubkey(),
        &[],
        1_000_000,
    )
    .unwrap();
    let mint_res = send_tx(&mut svm, &[mint_to_ix.clone()], &payer, &[&mint_authority]);
    assert!(
        mint_res.is_err(),
        "Minting to a frozen account should fail before KYC"
    );

    // 4. KYC Cleared: Freeze authority thaws token account A
    let thaw_a = build_thaw_account_ix(
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &freeze_authority.pubkey(),
    )
    .unwrap();
    send_tx(&mut svm, &[thaw_a], &payer, &[&freeze_authority]).unwrap();

    // Verify token account A is now Initialized (Active)
    let acc_a_thawed = svm.get_account(&token_account_a.pubkey()).unwrap();
    let state_a_thawed = StateWithExtensions::<Account>::unpack(&acc_a_thawed.data).unwrap();
    assert_eq!(state_a_thawed.base.state, AccountState::Initialized);

    // Now minting succeeds after thawing
    let mint_success_ix = mint_to(
        &spl_token_2022::id(),
        &mint_keypair.pubkey(),
        &token_account_a.pubkey(),
        &mint_authority.pubkey(),
        &[],
        500_000,
    )
    .unwrap();
    send_tx(&mut svm, &[mint_success_ix], &payer, &[&mint_authority]).unwrap();

    // 5. Thaw token account B and execute transfer
    let thaw_b = build_thaw_account_ix(
        &token_account_b.pubkey(),
        &mint_keypair.pubkey(),
        &freeze_authority.pubkey(),
    )
    .unwrap();
    send_tx(&mut svm, &[thaw_b], &payer, &[&freeze_authority]).unwrap();

    let mint_acc = svm.get_account(&mint_keypair.pubkey()).unwrap();
    let fee = get_transfer_fee(&mint_acc.data, 0, 100_000).unwrap();
    let transfer_ix = build_transfer_ix(
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &token_account_b.pubkey(),
        &user_a.pubkey(),
        100_000,
        MINT_DECIMALS,
        fee,
    )
    .unwrap();
    send_tx(&mut svm, &[transfer_ix], &payer, &[&user_a]).unwrap();

    // 6. Freeze authority can re-freeze account (e.g. regulatory sanctions)
    let freeze_a = build_freeze_account_ix(
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &freeze_authority.pubkey(),
    )
    .unwrap();
    send_tx(&mut svm, &[freeze_a], &payer, &[&freeze_authority]).unwrap();

    let acc_a_frozen = svm.get_account(&token_account_a.pubkey()).unwrap();
    let state_a_frozen = StateWithExtensions::<Account>::unpack(&acc_a_frozen.data).unwrap();
    assert_eq!(state_a_frozen.base.state, AccountState::Frozen);

    println!("✅ Task 4: KYC freeze/thaw lifecycle verified");
}
