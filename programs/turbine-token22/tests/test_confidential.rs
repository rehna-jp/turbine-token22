use {
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_pubkey::Pubkey,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
    spl_token_2022::{
        extension::{
            confidential_transfer::ConfidentialTransferMint,
            permanent_delegate::PermanentDelegate,
            transfer_fee::TransferFeeConfig,
            BaseStateWithExtensions, StateWithExtensions,
        },
        state::Mint,
    },
    turbine_token22::{
        constants::*,
        instructions::confidential::*,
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
fn test_reissued_mint_with_permanent_delegate_and_confidential_transfers() {
    let mut svm = LiteSVM::new();
    let payer = Keypair::new();
    let mint_keypair = Keypair::new();
    let mint_authority = Keypair::new();
    let freeze_authority = Keypair::new();
    let fee_authority = Keypair::new();
    let close_authority = Keypair::new();
    let permanent_delegate = Keypair::new();

    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();

    // 1. Calculate space for all 6 stacked extensions
    let space = calculate_reissued_mint_size().unwrap();
    let rent_lamports = svm.minimum_balance_for_rent_exemption(space);

    // 2. Build instructions in exact protocol order
    let ixs = create_reissued_mint_instructions(
        &payer.pubkey(),
        &mint_keypair.pubkey(),
        &mint_authority.pubkey(),
        &freeze_authority.pubkey(),
        &fee_authority.pubkey(),
        &close_authority.pubkey(),
        &permanent_delegate.pubkey(),
        MINT_DECIMALS,
        TRANSFER_FEE_BASIS_POINTS,
        MAX_FEE,
        rent_lamports,
        space,
    );

    // 3. Submit transaction (only payer and mint_keypair are signers)
    send_tx(&mut svm, &ixs, &payer, &[&mint_keypair]).unwrap();

    // 4. Verify state exclusively through StateWithExtensions
    let mint_account = svm.get_account(&mint_keypair.pubkey()).unwrap();
    let mint_state = StateWithExtensions::<Mint>::unpack(&mint_account.data).unwrap();

    assert!(mint_state.base.is_initialized);
    assert_eq!(mint_state.base.decimals, MINT_DECIMALS);

    // Verify PermanentDelegate extension
    let pd = mint_state.get_extension::<PermanentDelegate>().unwrap();
    let pd_key: Option<Pubkey> = Option::<Pubkey>::from(pd.delegate);
    assert_eq!(pd_key, Some(permanent_delegate.pubkey()));

    // Verify ConfidentialTransferMint extension with manual approval policy
    let ct = mint_state.get_extension::<ConfidentialTransferMint>().unwrap();
    assert_eq!(bool::from(ct.auto_approve_new_accounts), false);
    let ct_authority: Option<Pubkey> = Option::<Pubkey>::from(ct.authority);
    assert_eq!(ct_authority, Some(mint_authority.pubkey()));

    // Verify TransferFeeConfig extension is preserved
    let fee_config = mint_state.get_extension::<TransferFeeConfig>().unwrap();
    assert_eq!(
        u16::from(fee_config.newer_transfer_fee.transfer_fee_basis_points),
        TRANSFER_FEE_BASIS_POINTS
    );

    println!("✅ Task 5: Re-issued mint created with PermanentDelegate & ConfidentialTransferMint (manual approval policy)");
}

#[test]
fn test_confidential_lifecycle_end_to_end() {
    use spl_token_2022::{
        extension::{
            confidential_transfer::{
                instruction::{apply_pending_balance, approve_account, configure_account, deposit},
                ConfidentialTransferAccount,
            },
            ExtensionType,
        },
        instruction::{initialize_account3, mint_to},
        solana_zk_sdk::encryption::{
            auth_encryption::AeKey,
            pod::auth_encryption::PodAeCiphertext,
        },
        state::Account,
    };
    use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

    let mut svm = LiteSVM::new();
    let payer = Keypair::new();
    let mint_keypair = Keypair::new();
    let mint_authority = Keypair::new();
    let freeze_authority = Keypair::new();
    let fee_authority = Keypair::new();
    let close_authority = Keypair::new();
    let permanent_delegate = Keypair::new();

    let user_a = Keypair::new();
    let token_account_a = Keypair::new();

    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();

    // 1. Create reissued mint
    let space = calculate_reissued_mint_size().unwrap();
    let rent_lamports = svm.minimum_balance_for_rent_exemption(space);

    let mint_ixs = create_reissued_mint_instructions(
        &payer.pubkey(),
        &mint_keypair.pubkey(),
        &mint_authority.pubkey(),
        &freeze_authority.pubkey(),
        &fee_authority.pubkey(),
        &close_authority.pubkey(),
        &permanent_delegate.pubkey(),
        MINT_DECIMALS,
        TRANSFER_FEE_BASIS_POINTS,
        MAX_FEE,
        rent_lamports,
        space,
    );
    send_tx(&mut svm, &mint_ixs, &payer, &[&mint_keypair]).unwrap();

    // 2. Create Token Account for user_a with ConfidentialTransferAccount extension
    let account_extensions = vec![
        ExtensionType::TransferFeeAmount,
        ExtensionType::ConfidentialTransferAccount,
        ExtensionType::ConfidentialTransferFeeAmount,
    ];
    let token_space = ExtensionType::try_calculate_account_len::<Account>(&account_extensions).unwrap();
    let token_rent = svm.minimum_balance_for_rent_exemption(token_space);

    let create_a_ix = solana_system_interface::instruction::create_account(
        &payer.pubkey(),
        &token_account_a.pubkey(),
        token_rent,
        token_space as u64,
        &spl_token_2022::id(),
    );
    let init_a_ix = initialize_account3(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &user_a.pubkey(),
    )
    .unwrap();
    send_tx(&mut svm, &[create_a_ix, init_a_ix], &payer, &[&token_account_a]).unwrap();

    // 3. KYC Thaw (thaw authority clears account)
    let thaw_ix = turbine_token22::instructions::kyc::build_thaw_account_ix(
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &freeze_authority.pubkey(),
    )
    .unwrap();
    send_tx(&mut svm, &[thaw_ix], &payer, &[&freeze_authority]).unwrap();

    // 4. Mint 1,000,000 public tokens to user A
    let mint_to_ix = mint_to(
        &spl_token_2022::id(),
        &mint_keypair.pubkey(),
        &token_account_a.pubkey(),
        &mint_authority.pubkey(),
        &[],
        1_000_000,
    )
    .unwrap();
    send_tx(&mut svm, &[mint_to_ix], &payer, &[&mint_authority]).unwrap();

    // 5. Lifecycle Step 1: ConfigureAccount (Owner-only)
    // Generate ElGamal keypair and ZK pubkey validity proof using matching v5 proof format
    let elgamal_keypair = solana_zk_sdk::encryption::elgamal::ElGamalKeypair::new_rand();
    let proof_data_v5 = solana_zk_sdk::zk_elgamal_proof_program::proof_data::PubkeyValidityProofData::new(&elgamal_keypair).unwrap();
    let proof_data_v4: &spl_token_2022::solana_zk_sdk::zk_elgamal_proof_program::proof_data::PubkeyValidityProofData = bytemuck::cast_ref(&proof_data_v5);
    let proof_location = ProofLocation::InstructionOffset(1.try_into().unwrap(), proof_data_v4);

    let ae_key = AeKey::new_rand();
    let zero_balance_ciphertext: PodAeCiphertext = ae_key.encrypt(0u64).into();

    let configure_ixs = configure_account(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &zero_balance_ciphertext,
        65536, // maximum_pending_balance_credit_counter (allows deposits & transfers into pending balance)
        &user_a.pubkey(),
        &[],
        proof_location,
    )
    .unwrap();
    // User A (the owner) signs ConfigureAccount
    send_tx(&mut svm, &configure_ixs, &payer, &[&user_a]).unwrap();

    // Verify account is configured but NOT yet approved (manual approval policy)
    let acc_data = svm.get_account(&token_account_a.pubkey()).unwrap();
    let acc_state = StateWithExtensions::<Account>::unpack(&acc_data.data).unwrap();
    let ct_acc = acc_state.get_extension::<ConfidentialTransferAccount>().unwrap();
    assert_eq!(bool::from(ct_acc.approved), false);

    // 6. Lifecycle Step 2: ApproveAccount (Mint Authority approves under manual policy)
    let approve_ix = approve_account(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        &mint_authority.pubkey(),
        &[],
    )
    .unwrap();
    send_tx(&mut svm, &[approve_ix], &payer, &[&mint_authority]).unwrap();

    // Verify account is now approved
    let acc_data = svm.get_account(&token_account_a.pubkey()).unwrap();
    let acc_state = StateWithExtensions::<Account>::unpack(&acc_data.data).unwrap();
    let ct_acc = acc_state.get_extension::<ConfidentialTransferAccount>().unwrap();
    assert_eq!(bool::from(ct_acc.approved), true);

    // 7. Lifecycle Step 3: DepositConfidentialTokens
    // Moves 400,000 tokens from public balance into pending confidential balance
    let deposit_amount = 400_000u64;
    let deposit_ix = deposit(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        &mint_keypair.pubkey(),
        deposit_amount,
        MINT_DECIMALS,
        &user_a.pubkey(),
        &[],
    )
    .unwrap();
    send_tx(&mut svm, &[deposit_ix], &payer, &[&user_a]).unwrap();

    // Verify public balance reduced by deposit_amount
    let acc_data = svm.get_account(&token_account_a.pubkey()).unwrap();
    let acc_state = StateWithExtensions::<Account>::unpack(&acc_data.data).unwrap();
    assert_eq!(acc_state.base.amount, 1_000_000 - deposit_amount);

    // 8. Lifecycle Step 4: ApplyPendingBalance
    // Commits pending balance into available balance (pending counter was incremented by 1 from deposit)
    let new_decryptable_balance: PodAeCiphertext = ae_key.encrypt(deposit_amount).into();
    let apply_ix = apply_pending_balance(
        &spl_token_2022::id(),
        &token_account_a.pubkey(),
        1, // expected pending balance credit counter after 1 deposit
        &new_decryptable_balance,
        &user_a.pubkey(),
        &[],
    )
    .unwrap();
    send_tx(&mut svm, &[apply_ix], &payer, &[&user_a]).unwrap();

    println!("✅ Task 6: Full confidential lifecycle (ConfigureAccount, ApproveAccount, Deposit, ApplyPendingBalance) verified");
}
