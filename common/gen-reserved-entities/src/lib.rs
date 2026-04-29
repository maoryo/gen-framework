//! Identity helpers for the platform's well-known genesis entities.

pub mod faucet;
pub mod fungible_token;
pub mod governance;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_entity_ids_are_deterministic_and_distinct() {
        let gov = governance::entity_id();
        let faucet = faucet::entity_id();
        let ft = fungible_token::entity_id();

        assert_eq!(gov, governance::entity_id());
        assert_eq!(faucet, faucet::entity_id());
        assert_eq!(ft, fungible_token::entity_id());

        assert_ne!(gov, faucet);
        assert_ne!(gov, ft);
        assert_ne!(faucet, ft);
    }
}
