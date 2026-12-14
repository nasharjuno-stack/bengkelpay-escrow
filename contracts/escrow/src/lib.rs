#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, symbol_short, token,
    Address, BytesN, Env,
};

// Stellar closes a ledger roughly every 5 seconds, so 17_280 ledgers is one day.
const DAY_IN_LEDGERS: u32 = 17_280;
const INSTANCE_BUMP_AMOUNT: u32 = 7 * DAY_IN_LEDGERS;
const INSTANCE_LIFETIME_THRESHOLD: u32 = INSTANCE_BUMP_AMOUNT - DAY_IN_LEDGERS;
const PERSISTENT_BUMP_AMOUNT: u32 = 30 * DAY_IN_LEDGERS;
const PERSISTENT_LIFETIME_THRESHOLD: u32 = PERSISTENT_BUMP_AMOUNT - DAY_IN_LEDGERS;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
    Created,
    Funded,
    Released,
    Refunded,
    Disputed,
    Resolved,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Escrow {
    pub id: u64,
    pub buyer: Address,
    pub seller: Address,
    pub arbiter: Address,
    pub token: Address,
    pub amount: i128,
    pub code_hash: BytesN<32>,
    pub status: Status,
    pub deadline: u64,
}

#[contracttype]
pub enum DataKey {
    Escrow(u64),
    Counter,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    InvalidAmount = 1,
    NotFound = 2,
    InvalidStatus = 3,
    Unauthorized = 4,
    CodeMismatch = 5,
    DeadlineNotPassed = 6,
    DeadlinePassed = 7,
}

#[contract]
pub struct EscrowContract;

#[contractimpl]
impl EscrowContract {
    /// Buyer opens an escrow for a workshop job. No funds move yet.
    pub fn create_escrow(
        env: Env,
        buyer: Address,
        seller: Address,
        arbiter: Address,
        token: Address,
        amount: i128,
        code_hash: BytesN<32>,
        deadline: u64,
    ) -> u64 {
        buyer.require_auth();
        if amount <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }

        let id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Counter)
            .unwrap_or(0u64)
            + 1;

        let escrow = Escrow {
            id,
            buyer,
            seller,
            arbiter,
            token,
            amount,
            code_hash,
            status: Status::Created,
            deadline,
        };

        Self::save(&env, &escrow);
        env.storage().instance().set(&DataKey::Counter, &id);
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);

        env.events().publish((symbol_short!("created"), id), amount);
        id
    }

    /// Buyer deposits the agreed amount into the contract.
    pub fn fund(env: Env, id: u64) {
        let mut escrow = Self::load(&env, id);
        escrow.buyer.require_auth();
        if escrow.status != Status::Created {
            panic_with_error!(&env, Error::InvalidStatus);
        }

        token::Client::new(&env, &escrow.token).transfer(
            &escrow.buyer,
            &env.current_contract_address(),
            &escrow.amount,
        );

        escrow.status = Status::Funded;
        Self::save(&env, &escrow);
        env.events()
            .publish((symbol_short!("funded"), id), escrow.amount);
    }

    /// Buyer confirms the job is done and pays the seller.
    pub fn release(env: Env, id: u64) {
        let mut escrow = Self::load(&env, id);
        escrow.buyer.require_auth();
        if escrow.status != Status::Funded {
            panic_with_error!(&env, Error::InvalidStatus);
        }

        Self::pay_seller(&env, &escrow);
        escrow.status = Status::Released;
        Self::save(&env, &escrow);
        env.events()
            .publish((symbol_short!("released"), id), escrow.amount);
    }

    /// Seller proves the job with the buyer's confirmation code (sha256 of it).
    /// Anyone holding the code can settle, so the seller never needs the buyer online.
    pub fn release_with_code(env: Env, id: u64, code_hash: BytesN<32>) {
        let mut escrow = Self::load(&env, id);
        if escrow.status != Status::Funded {
            panic_with_error!(&env, Error::InvalidStatus);
        }
        if code_hash != escrow.code_hash {
            panic_with_error!(&env, Error::CodeMismatch);
        }

        Self::pay_seller(&env, &escrow);
        escrow.status = Status::Released;
        Self::save(&env, &escrow);
        env.events()
            .publish((symbol_short!("released"), id), escrow.amount);
    }

    /// Seller cancels the job and returns the money to the buyer.
    pub fn refund(env: Env, id: u64) {
        let mut escrow = Self::load(&env, id);
        escrow.seller.require_auth();
        if escrow.status != Status::Funded && escrow.status != Status::Disputed {
            panic_with_error!(&env, Error::InvalidStatus);
        }

        Self::pay_buyer(&env, &escrow);
        escrow.status = Status::Refunded;
        Self::save(&env, &escrow);
        env.events()
            .publish((symbol_short!("refunded"), id), escrow.amount);
    }

    /// Buyer takes the money back when the workshop misses the deadline.
    pub fn claim_refund_after_deadline(env: Env, id: u64) {
        let mut escrow = Self::load(&env, id);
        escrow.buyer.require_auth();
        if escrow.status != Status::Funded {
            panic_with_error!(&env, Error::InvalidStatus);
        }
        if env.ledger().timestamp() < escrow.deadline {
            panic_with_error!(&env, Error::DeadlineNotPassed);
        }

        Self::pay_buyer(&env, &escrow);
        escrow.status = Status::Refunded;
        Self::save(&env, &escrow);
        env.events()
            .publish((symbol_short!("refunded"), id), escrow.amount);
    }

    /// Either side freezes the money until the arbiter decides.
    pub fn open_dispute(env: Env, id: u64, opener: Address) {
        let mut escrow = Self::load(&env, id);
        if escrow.status != Status::Funded {
            panic_with_error!(&env, Error::InvalidStatus);
        }
        if opener != escrow.buyer && opener != escrow.seller {
            panic_with_error!(&env, Error::Unauthorized);
        }
        opener.require_auth();
        escrow.status = Status::Disputed;
        Self::save(&env, &escrow);
        env.events().publish((symbol_short!("dispute"), id), ());
    }

    /// Arbiter settles a dispute: true pays the seller, false refunds the buyer.
    pub fn resolve_dispute(env: Env, id: u64, release_to_seller: bool) {
        let mut escrow = Self::load(&env, id);
        escrow.arbiter.require_auth();
        if escrow.status != Status::Disputed {
            panic_with_error!(&env, Error::InvalidStatus);
        }

        if release_to_seller {
            Self::pay_seller(&env, &escrow);
        } else {
            Self::pay_buyer(&env, &escrow);
        }
        escrow.status = Status::Resolved;
        Self::save(&env, &escrow);
        env.events()
            .publish((symbol_short!("resolved"), id), release_to_seller);
    }

    pub fn get_escrow(env: Env, id: u64) -> Escrow {
        Self::load(&env, id)
    }

    pub fn get_status(env: Env, id: u64) -> Status {
        Self::load(&env, id).status
    }

    fn pay_seller(env: &Env, escrow: &Escrow) {
        token::Client::new(env, &escrow.token).transfer(
            &env.current_contract_address(),
            &escrow.seller,
            &escrow.amount,
        );
    }

    fn pay_buyer(env: &Env, escrow: &Escrow) {
        token::Client::new(env, &escrow.token).transfer(
            &env.current_contract_address(),
            &escrow.buyer,
            &escrow.amount,
        );
    }

    fn load(env: &Env, id: u64) -> Escrow {
        let key = DataKey::Escrow(id);
        let escrow: Escrow = match env.storage().persistent().get(&key) {
            Some(e) => e,
            None => panic_with_error!(env, Error::NotFound),
        };
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
        escrow
    }

    fn save(env: &Env, escrow: &Escrow) {
        let key = DataKey::Escrow(escrow.id);
        env.storage().persistent().set(&key, escrow);
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
    }
}

mod test;
