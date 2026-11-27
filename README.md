# Turbine Token-2022 Remittance Stablecoin

An implementation of a regulatory-compliant remittance stablecoin using **Solana SPL Token Extensions (Token-2022)**.

---

## Architecture Overview

The remittance stablecoin protocol enforces compliance and monetization at the Solana protocol level:
1. **TransferFeeConfig**: Configures an on-chain protocol fee on every transfer (issuer revenue) with dynamic epoch-based fee calculation.
2. **MetadataPointer**: Directly points to the mint account itself, storing token metadata on-chain without requiring an external off-chain registry.
3. **DefaultAccountState**: Every newly initialized token account is automatically created in a `Frozen` state, enforcing KYC verification before users can transact.
4. **MintCloseAuthority**: Allows the designated authority to decommission and close the mint, reclaiming rent lamports.
5. **PermanentDelegate**: Enables regulatory seizure by delegating transfer/burn authority across any token account.
6. **ConfidentialTransferMint**: Enables encrypted (ElGamal ciphertext) token balances with a manual approval policy (`auto_approve_new_accounts = false`).
7. **ConfidentialTransferFeeConfig**: Enforces encrypted transfer fee withholding in tandem with `TransferFeeConfig` (required by the Token-2022 protocol when stacking fees with confidentiality).

---

## Critical Token-2022 Implementation Details

### 1. Account Sizing & Strict Instruction Ordering
Token-2022 accounts require pre-allocation of Type-Length-Value (TLV) extension segments. Space is calculated using:
```rust
ExtensionType::try_calculate_account_len::<Mint>(&[...])
```
**Strict Ordering Rule**: All extension initialization instructions must be executed **before** `initialize_mint2`. Once `initialize_mint2` executes, the mint account structure is sealed.
1. `system_instruction::create_account`
2. `initialize_transfer_fee_config`
3. `initialize_metadata_pointer`
4. `initialize_default_account_state` (`AccountState::Frozen`)
5. `initialize_mint_close_authority`
6. *(Optional Re-issue)* `initialize_permanent_delegate`
7. *(Optional Re-issue)* `initialize_confidential_transfer_mint`
8. *(Optional Re-issue)* `initialize_confidential_transfer_fee_config`
9. `initialize_mint2`
10. `token_metadata::initialize`

### 2. State Inspection via `StateWithExtensions`
Classic `Mint::unpack` or `Account::unpack` only decodes the base struct bytes and ignores or fails on extension TLVs. All state parsing across this project exclusively uses:
```rust
let mint_state = StateWithExtensions::<Mint>::unpack(&account_data)?;
let fee_config = mint_state.get_extension::<TransferFeeConfig>()?;
```

### 3. Dynamic Epoch Fee Calculation
Transfers use `transfer_checked_with_fee` instead of `transfer` or `transfer_checked`. The expected fee is computed dynamically using:
```rust
let fee = fee_config.calculate_epoch_fee(current_epoch, transfer_amount)
    .ok_or("fee overflow")?;
```
This guarantees fees are calculated against the active epoch's fee rate schedule rather than an out-of-date cached rate.

### 4. KYC Unfreeze vs Default Account State
- **Mint-Level (`update_default_account_state`)**: Alters default state for future accounts only; existing accounts remain frozen.
- **Account-Level (`thaw_account`)**: The freeze authority specifically thaws a verified user's token account from `Frozen` to `Initialized`, completing the KYC onboarding flow.

---

## Written Finding: The Permanent Delegate vs. Confidential System Gap

### Question:
> *What happens if a sanctioned user moves their balance into the confidential system before the permanent delegate acts?*

### Analysis & Regulatory Implications:
1. **Base Layer vs. Encrypted Cryptographic Layer**:
   - `PermanentDelegate` is an authority on the public SPL Token layer. It permits the delegate to sign standard `transfer`, `burn`, and `transfer_checked` instructions for any token account without the owner's signature.
   - These base instructions operate strictly on the public `amount: u64` field in the token account.

2. **The Confidential Balance Shield**:
   - When a user moves funds into the confidential system via `DepositConfidentialTokens`, their plaintext public `amount` decreases, and their confidential balance increases in the form of twisted ElGamal ciphertexts (`pending_balance_lo/hi` and `available_balance`).
   - Operating on confidential balances (e.g. transfers, burns, withdrawals) requires zero-knowledge proofs (such as ciphertext validity and range proofs) generated with the account owner's private ElGamal key.

3. **The Seizure Failure**:
   - The `PermanentDelegate` does **not** possess the user's private ElGamal key.
   - Solana Token-2022 does not provide a unilateral "seize confidential balance" instruction for the permanent delegate.
   - **Conclusion**: If a sanctioned user deposits their funds into the confidential extension before the permanent delegate executes a seizure, **the funds become completely immune to seizure by the permanent delegate**. The delegate cannot burn or transfer the encrypted tokens.

4. **Mitigations**:
   - Setting `auto_approve_new_accounts = false` (manual approval policy) prevents unvetted accounts from enabling confidential transfers.
   - The freeze authority can freeze the account (`freeze_account`), preventing the user from executing further confidential transfers or withdrawing back to public balance, freezing the funds in limbo.
   - Configuring an auditor ElGamal public key on the mint allows the issuer/regulator to decrypt transaction amounts and balances, though unilateral seizure of encrypted funds remains cryptographically blocked without program-level support.

---

## Running the Tests

To run the complete test suite:

```bash
cargo test -- --nocapture
```

Individual test targets:
- `test_create_stacked_mint`: Verifies Task 1 (stacked extensions, sizing, ordering) & Task 3 (`StateWithExtensions`).
- `test_transfer_with_dynamic_fee`: Verifies Task 2 (`transfer_checked_with_fee`, `calculate_epoch_fee`).
- `test_kyc_freeze_thaw_lifecycle`: Verifies Task 4 (frozen-by-default KYC unfreeze and re-freeze).
- `test_reissued_mint_with_permanent_delegate_and_confidential_transfers`: Verifies Task 5 (re-issued mint with PermanentDelegate & ConfidentialTransferMint).
- `test_confidential_lifecycle_end_to_end`: Verifies Task 6 (end-to-end confidential lifecycle: ElGamal keygen, ZK PubkeyValidity proof, owner-only ConfigureAccount, authority manual ApproveAccount, DepositConfidentialTokens, and ApplyPendingBalance).
