// Bring in all submodules
pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

// Flatten the public API
pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("PwzAAirNLkKxffR8PKsYfeXoKragVmdh8F4KGntGgQV");

#[program]
pub mod turbine_token22 {
    use super::*;

    // Placeholder — real logic is in tests calling Token-2022 directly.
    // Task 7 (optional): add a delegate_transfer instruction here later.
    pub fn placeholder(_ctx: Context<Placeholder>) -> Result<()> {
        Ok(())
    }
}
// Minimal accounts context so the program compiles
#[derive(Accounts)]
pub struct Placeholder<'info> {
    pub payer: Signer<'info>,

}
