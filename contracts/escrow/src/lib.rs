#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, token,
    Address, Bytes, BytesN, Env,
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
    Cancelled,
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
    InvalidParties = 7,
    InvalidDeadline = 8,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Created {
    #[topic]
    pub id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Funded {
    #[topic]
    pub id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Released {
    #[topic]
    pub id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refunded {
    #[topic]
    pub id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Disputed {
    #[topic]
    pub id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolved {
    #[topic]
    pub id: u64,
    pub release_to_seller: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cancelled {
    #[topic]
    pub id: u64,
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
        if buyer == seller || arbiter == buyer || arbiter == seller {
            panic_with_error!(&env, Error::InvalidParties);
        }
        if deadline <= env.ledger().timestamp() {
            panic_with_error!(&env, Error::InvalidDeadline);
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

        Created { id, amount }.publish(&env);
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
        Funded { id, amount: escrow.amount }.publish(&env);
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
        Released { id, amount: escrow.amount }.publish(&env);
    }

    /// Seller proves the job with the buyer's secret confirmation code.
    /// Only the sha256 of the code is stored on-chain, so reading the escrow
    /// does not reveal the code and anyone holding the code can settle.
    pub fn release_with_code(env: Env, id: u64, code: Bytes) {
        let mut escrow = Self::load(&env, id);
        if escrow.status != Status::Funded {
            panic_with_error!(&env, Error::InvalidStatus);
        }
        let digest = env.crypto().sha256(&code).to_array();
        let code_hash = BytesN::<32>::from_array(&env, &digest);
        if code_hash != escrow.code_hash {
            panic_with_error!(&env, Error::CodeMismatch);
        }

        Self::pay_seller(&env, &escrow);
        escrow.status = Status::Released;
        Self::save(&env, &escrow);
        Released { id, amount: escrow.amount }.publish(&env);
    }

    /// Seller cancels the job and returns the money to the buyer.
    /// Only while funded: once a dispute is open, the arbiter decides.
    pub fn refund(env: Env, id: u64) {
        let mut escrow = Self::load(&env, id);
        escrow.seller.require_auth();
        if escrow.status != Status::Funded {
            panic_with_error!(&env, Error::InvalidStatus);
        }

        Self::pay_buyer(&env, &escrow);
        escrow.status = Status::Refunded;
        Self::save(&env, &escrow);
        Refunded { id, amount: escrow.amount }.publish(&env);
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
        Refunded { id, amount: escrow.amount }.publish(&env);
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
        Disputed { id }.publish(&env);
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
        Resolved { id, release_to_seller }.publish(&env);
    }

    /// Buyer cancels an escrow that was never funded.
    pub fn cancel(env: Env, id: u64) {
        let mut escrow = Self::load(&env, id);
        escrow.buyer.require_auth();
        if escrow.status != Status::Created {
            panic_with_error!(&env, Error::InvalidStatus);
        }
        escrow.status = Status::Cancelled;
        Self::save(&env, &escrow);
        Cancelled { id }.publish(&env);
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

    /// Read-only load: bumps nothing, so get_escrow/get_status stay pure reads.
    fn load(env: &Env, id: u64) -> Escrow {
        let key = DataKey::Escrow(id);
        match env.storage().persistent().get(&key) {
            Some(e) => e,
            None => panic_with_error!(env, Error::NotFound),
        }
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
