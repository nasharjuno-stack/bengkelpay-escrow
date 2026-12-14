#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, token, Address, BytesN, Env};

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

fn code_hash(env: &Env, seed: u8) -> BytesN<32> {
    BytesN::from_array(env, &[seed; 32])
}

fn balance(env: &Env, token: &Address, who: &Address) -> i128 {
    token::Client::new(env, token).balance(who)
}

#[test]
fn happy_path_release() {
    let c = setup();
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &500, &code_hash(&c.env, 1), &0,
    );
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
fn release_with_code_needs_matching_hash() {
    let c = setup();
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &300, &code_hash(&c.env, 7), &0,
    );
    c.client().fund(&id);

    let wrong = c.client().try_release_with_code(&id, &code_hash(&c.env, 8));
    assert_eq!(wrong, Err(Ok(Error::CodeMismatch)));
    assert_eq!(c.client().get_status(&id), Status::Funded);

    c.client().release_with_code(&id, &code_hash(&c.env, 7));
    assert_eq!(c.client().get_status(&id), Status::Released);
    assert_eq!(balance(&c.env, &c.token, &c.seller), 300);
}

#[test]
fn cannot_fund_twice() {
    let c = setup();
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &100, &code_hash(&c.env, 1), &0,
    );
    c.client().fund(&id);
    assert_eq!(c.client().try_fund(&id), Err(Ok(Error::InvalidStatus)));
}

#[test]
fn refund_returns_money_to_buyer() {
    let c = setup();
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &250, &code_hash(&c.env, 1), &0,
    );
    c.client().fund(&id);
    c.client().refund(&id);
    assert_eq!(c.client().get_status(&id), Status::Refunded);
    assert_eq!(balance(&c.env, &c.token, &c.buyer), 1_000);
}

#[test]
fn deadline_refund_only_after_deadline() {
    let c = setup();
    c.env.ledger().with_mut(|l| l.timestamp = 1_000);
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &150, &code_hash(&c.env, 1), &2_000,
    );
    c.client().fund(&id);

    let early = c.client().try_claim_refund_after_deadline(&id);
    assert_eq!(early, Err(Ok(Error::DeadlineNotPassed)));

    c.env.ledger().with_mut(|l| l.timestamp = 2_001);
    c.client().claim_refund_after_deadline(&id);
    assert_eq!(c.client().get_status(&id), Status::Refunded);
    assert_eq!(balance(&c.env, &c.token, &c.buyer), 1_000);
}

#[test]
fn dispute_resolved_to_seller() {
    let c = setup();
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &400, &code_hash(&c.env, 1), &0,
    );
    c.client().fund(&id);
    c.client().open_dispute(&id, &c.buyer);
    assert_eq!(c.client().get_status(&id), Status::Disputed);

    c.client().resolve_dispute(&id, &true);
    assert_eq!(c.client().get_status(&id), Status::Resolved);
    assert_eq!(balance(&c.env, &c.token, &c.seller), 400);
}

#[test]
fn dispute_resolved_to_buyer() {
    let c = setup();
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &400, &code_hash(&c.env, 1), &0,
    );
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
    let id = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &100, &code_hash(&c.env, 1), &0,
    );
    c.client().fund(&id);
    assert_eq!(
        c.client().try_open_dispute(&id, &outsider),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn zero_amount_rejected() {
    let c = setup();
    let res = c.client().try_create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &0, &code_hash(&c.env, 1), &0,
    );
    assert_eq!(res, Err(Ok(Error::InvalidAmount)));
}

#[test]
fn missing_escrow_returns_not_found() {
    let c = setup();
    assert_eq!(c.client().try_get_status(&99), Err(Ok(Error::NotFound)));
}

#[test]
fn ids_increment() {
    let c = setup();
    let a = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &10, &code_hash(&c.env, 1), &0,
    );
    let b = c.client().create_escrow(
        &c.buyer, &c.seller, &c.arbiter, &c.token, &10, &code_hash(&c.env, 2), &0,
    );
    assert_eq!((a, b), (1, 2));
}
