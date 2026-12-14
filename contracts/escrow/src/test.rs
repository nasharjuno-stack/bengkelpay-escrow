#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Bytes, BytesN, Env,
};

const DEADLINE: u64 = 10_000;

struct Ctx {
    env: Env,
    contract: Address,
    buyer: Address,
    seller: Address,
    arbiter: Address,
    token: Address,
}

impl Ctx {
    fn client(&self) -> EscrowContractClient<'_> {
        EscrowContractClient::new(&self.env, &self.contract)
    }

    fn open(&self, amount: i128) -> u64 {
        let (_, hash) = code(&self.env, "kode-rahasia");
        self.client().create_escrow(
            &self.buyer, &self.seller, &self.arbiter, &self.token, &amount, &hash, &DEADLINE,
        )
    }
}

fn setup() -> Ctx {
    let env = Env::default();
    env.mock_all_auths();

    let contract = env.register(EscrowContract, ());
    let buyer = Address::generate(&env);
    let seller = Address::generate(&env);
    let arbiter = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let asset = env.register_stellar_asset_contract_v2(token_admin);
    let token = asset.address();
    token::StellarAssetClient::new(&env, &token).mint(&buyer, &1_000);

    Ctx { env, contract, buyer, seller, arbiter, token }
}

/// Returns the secret code and the sha256 hash the contract stores.
fn code(env: &Env, text: &str) -> (Bytes, BytesN<32>) {
    let bytes = Bytes::from_slice(env, text.as_bytes());
    let digest = env.crypto().sha256(&bytes).to_array();
    (bytes, BytesN::from_array(env, &digest))
}

fn balance(env: &Env, token: &Address, who: &Address) -> i128 {
    token::Client::new(env, token).balance(who)
}

#[test]
fn happy_path_release() {
    let c = setup();
    let id = c.open(500);
    assert_eq!(id, 1);
    assert_eq!(c.client().get_status(&id), Status::Created);

    c.client().fund(&id);
    assert_eq!(c.client().get_status(&id), Status::Funded);
    assert_eq!(balance(&c.env, &c.token, &c.buyer), 500);

    c.client().release(&id);
    assert_eq!(c.client().get_status(&id), Status::Released);
    assert_eq!(balance(&c.env, &c.token, &c.seller), 500);
}

#[test]
fn release_with_code_needs_the_secret_code() {
    let c = setup();
    let id = c.open(300);
    c.client().fund(&id);

    let (wrong, _) = code(&c.env, "kode-palsu");
    assert!(c.client().try_release_with_code(&id, &wrong).is_err());
    assert_eq!(c.client().get_status(&id), Status::Funded);

    let (right, _) = code(&c.env, "kode-rahasia");
    c.client().release_with_code(&id, &right);
    assert_eq!(c.client().get_status(&id), Status::Released);
    assert_eq!(balance(&c.env, &c.token, &c.seller), 300);
}

/// The stored hash is public via get_escrow; sending it back as the "code"
/// must not release anything.
#[test]
fn public_hash_is_not_the_code() {
    let c = setup();
    let id = c.open(200);
    c.client().fund(&id);

    let stored = c.client().get_escrow(&id).code_hash;
    let as_code = Bytes::from_slice(&c.env, &stored.to_array());
    assert!(c.client().try_release_with_code(&id, &as_code).is_err());
    assert_eq!(c.client().get_status(&id), Status::Funded);
}

#[test]
fn cannot_fund_twice() {
    let c = setup();
    let id = c.open(100);
    c.client().fund(&id);
    assert!(c.client().try_fund(&id).is_err());
}

#[test]
fn cannot_release_twice() {
    let c = setup();
    let id = c.open(100);
    c.client().fund(&id);
    c.client().release(&id);
    assert!(c.client().try_release(&id).is_err());
}

#[test]
fn refund_returns_money_to_buyer() {
    let c = setup();
    let id = c.open(250);
    c.client().fund(&id);
    c.client().refund(&id);
    assert_eq!(c.client().get_status(&id), Status::Refunded);
    assert_eq!(balance(&c.env, &c.token, &c.buyer), 1_000);
}

#[test]
fn deadline_refund_only_after_deadline() {
    let c = setup();
    c.env.ledger().with_mut(|l| l.timestamp = 1_000);
    let id = c.open(150);
    c.client().fund(&id);

    assert!(c.client().try_claim_refund_after_deadline(&id).is_err());

    // Exactly at the deadline the claim is already allowed.
    c.env.ledger().with_mut(|l| l.timestamp = DEADLINE);
    c.client().claim_refund_after_deadline(&id);
    assert_eq!(c.client().get_status(&id), Status::Refunded);
    assert_eq!(balance(&c.env, &c.token, &c.buyer), 1_000);
}

#[test]
fn dispute_freezes_the_money() {
    let c = setup();
    let id = c.open(400);
    c.client().fund(&id);
    c.client().open_dispute(&id, &c.buyer);
    assert_eq!(c.client().get_status(&id), Status::Disputed);

    assert!(c.client().try_release(&id).is_err());
    assert!(c.client().try_refund(&id).is_err());
    assert!(c.client().try_claim_refund_after_deadline(&id).is_err());
}

#[test]
fn dispute_resolved_to_seller() {
    let c = setup();
    let id = c.open(400);
    c.client().fund(&id);
    c.client().open_dispute(&id, &c.buyer);

    c.client().resolve_dispute(&id, &true);
    assert_eq!(c.client().get_status(&id), Status::Resolved);
    assert_eq!(balance(&c.env, &c.token, &c.seller), 400);
}

#[test]
fn dispute_resolved_to_buyer() {
    let c = setup();
    let id = c.open(400);
    c.client().fund(&id);
    c.client().open_dispute(&id, &c.seller);
    c.client().resolve_dispute(&id, &false);
    assert_eq!(c.client().get_status(&id), Status::Resolved);
    assert_eq!(balance(&c.env, &c.token, &c.buyer), 1_000);
}

#[test]
fn outsider_cannot_open_dispute() {
    let c = setup();
    let outsider = Address::generate(&c.env);
    let id = c.open(100);
    c.client().fund(&id);
    assert!(c.client().try_open_dispute(&id, &outsider).is_err());
}

#[test]
fn cancel_only_before_funding() {
    let c = setup();
    let id = c.open(100);
    c.client().cancel(&id);
    assert_eq!(c.client().get_status(&id), Status::Cancelled);

    let id2 = c.open(100);
    c.client().fund(&id2);
    assert!(c.client().try_cancel(&id2).is_err());
}

#[test]
fn zero_amount_rejected() {
    let c = setup();
    let (_, hash) = code(&c.env, "x");
    let res = c.client().try_create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &0, &hash, &DEADLINE,
    );
    assert!(res.is_err());
}

#[test]
fn same_parties_rejected() {
    let c = setup();
    let (_, hash) = code(&c.env, "x");
    // Arbiter equal to buyer would bias every dispute.
    let res = c.client().try_create_escrow(
        &c.buyer, &c.seller, &c.buyer, &c.token, &100, &hash, &DEADLINE,
    );
    assert!(res.is_err());
}

#[test]
fn past_deadline_rejected() {
    let c = setup();
    c.env.ledger().with_mut(|l| l.timestamp = 5_000);
    let (_, hash) = code(&c.env, "x");
    let res = c.client().try_create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &100, &hash, &4_999,
    );
    assert!(res.is_err());
}

#[test]
fn missing_escrow_returns_not_found() {
    let c = setup();
    assert!(c.client().try_get_status(&99).is_err());
}

#[test]
fn ids_increment() {
    let c = setup();
    let a = c.open(10);
    let b = c.open(10);
    assert_eq!((a, b), (1, 2));
}

/// With no mocked auth at all, state-changing calls must fail: proves
/// require_auth is really enforced and not bypassed by the contract.
#[test]
fn auth_is_enforced() {
    let c = setup();
    let id = c.open(100);
    c.env.mock_auths(&[]);
    assert!(c.client().try_fund(&id).is_err());
    assert!(c.client().try_cancel(&id).is_err());
    assert_eq!(c.client().get_status(&id), Status::Created);
}
