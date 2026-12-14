#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, token, Address, BytesN, Env};

struct Setup {
    env: Env,
    client: EscrowContractClient<'static>,
    buyer: Address,
    seller: Address,
    arbiter: Address,
    token: Address,
}

fn setup() -> Setup {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let buyer = Address::generate(&env);
    let seller = Address::generate(&env);
    let arbiter = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token = token_id.address();
    let asset_client = token::StellarAssetClient::new(&env, &token);
    asset_client.mint(&buyer, &1_000);

    Setup { env, client, buyer, seller, arbiter, token }
}

fn code_hash(env: &Env, seed: u8) -> BytesN<32> {
    BytesN::from_array(env, &[seed; 32])
}

fn balance(env: &Env, token: &Address, who: &Address) -> i128 {
    token::Client::new(env, token).balance(who)
}

#[test]
fn happy_path_release() {
    let s = setup();
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &500, &code_hash(&s.env, 1), &0,
    );
    assert_eq!(id, 1);
    assert_eq!(s.client.get_status(&id), Status::Created);

    s.client.fund(&id);
    assert_eq!(s.client.get_status(&id), Status::Funded);
    assert_eq!(balance(&s.env, &s.token, &s.buyer), 500);

    s.client.release(&id);
    assert_eq!(s.client.get_status(&id), Status::Released);
    assert_eq!(balance(&s.env, &s.token, &s.seller), 500);
}

#[test]
fn release_with_code_needs_matching_hash() {
    let s = setup();
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &300, &code_hash(&s.env, 7), &0,
    );
    s.client.fund(&id);

    let wrong = s.client.try_release_with_code(&id, &code_hash(&s.env, 8));
    assert_eq!(wrong, Err(Ok(Error::CodeMismatch)));
    assert_eq!(s.client.get_status(&id), Status::Funded);

    s.client.release_with_code(&id, &code_hash(&s.env, 7));
    assert_eq!(s.client.get_status(&id), Status::Released);
    assert_eq!(balance(&s.env, &s.token, &s.seller), 300);
}

#[test]
fn cannot_fund_twice() {
    let s = setup();
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &100, &code_hash(&s.env, 1), &0,
    );
    s.client.fund(&id);
    assert_eq!(s.client.try_fund(&id), Err(Ok(Error::InvalidStatus)));
}

#[test]
fn refund_returns_money_to_buyer() {
    let s = setup();
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &250, &code_hash(&s.env, 1), &0,
    );
    s.client.fund(&id);
    s.client.refund(&id);
    assert_eq!(s.client.get_status(&id), Status::Refunded);
    assert_eq!(balance(&s.env, &s.token, &s.buyer), 1_000);
}

#[test]
fn deadline_refund_only_after_deadline() {
    let s = setup();
    s.env.ledger().with_mut(|l| l.timestamp = 1_000);
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &150, &code_hash(&s.env, 1), &2_000,
    );
    s.client.fund(&id);

    let early = s.client.try_claim_refund_after_deadline(&id);
    assert_eq!(early, Err(Ok(Error::DeadlineNotPassed)));

    s.env.ledger().with_mut(|l| l.timestamp = 2_001);
    s.client.claim_refund_after_deadline(&id);
    assert_eq!(s.client.get_status(&id), Status::Refunded);
    assert_eq!(balance(&s.env, &s.token, &s.buyer), 1_000);
}

#[test]
fn dispute_resolved_to_seller() {
    let s = setup();
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &400, &code_hash(&s.env, 1), &0,
    );
    s.client.fund(&id);
    s.client.open_dispute(&id, &s.buyer);
    assert_eq!(s.client.get_status(&id), Status::Disputed);

    s.client.resolve_dispute(&id, &true);
    assert_eq!(s.client.get_status(&id), Status::Resolved);
    assert_eq!(balance(&s.env, &s.token, &s.seller), 400);
}

#[test]
fn dispute_resolved_to_buyer() {
    let s = setup();
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &400, &code_hash(&s.env, 1), &0,
    );
    s.client.fund(&id);
    s.client.open_dispute(&id, &s.seller);
    s.client.resolve_dispute(&id, &false);
    assert_eq!(s.client.get_status(&id), Status::Resolved);
    assert_eq!(balance(&s.env, &s.token, &s.buyer), 1_000);
}

#[test]
fn outsider_cannot_open_dispute() {
    let s = setup();
    let outsider = Address::generate(&s.env);
    let id = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &100, &code_hash(&s.env, 1), &0,
    );
    s.client.fund(&id);
    assert_eq!(
        s.client.try_open_dispute(&id, &outsider),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn zero_amount_rejected() {
    let s = setup();
    let res = s.client.try_create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &0, &code_hash(&s.env, 1), &0,
    );
    assert_eq!(res, Err(Ok(Error::InvalidAmount)));
}

#[test]
fn missing_escrow_returns_not_found() {
    let s = setup();
    assert_eq!(s.client.try_get_status(&99), Err(Ok(Error::NotFound)));
}

#[test]
fn ids_increment() {
    let s = setup();
    let a = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &10, &code_hash(&s.env, 1), &0,
    );
    let b = s.client.create_escrow(
        &s.buyer, &s.seller, &s.arbiter, &s.token, &10, &code_hash(&s.env, 2), &0,
    );
    assert_eq!((a, b), (1, 2));
}
