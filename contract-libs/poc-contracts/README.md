# Proof-of-Concept Contracts

> **⚠️ DISCLAIMER: This is proof-of-concept/educational code and is NOT production-ready.**
>
> These contracts are provided for demonstration, learning, exploration, and research purposes only. They have not been audited, tested for production use, or designed with security best practices for real-world deployment.

This directory contains proof-of-concept smart contracts built using the Gen framework. These contracts serve as:

- **Learning resources** for understanding how to build contracts with Gen
- **Reference implementations** for common patterns and use cases
- **Exploration and research** tools for experimenting with contract design patterns
- **Integration testing** examples for development workflows

## Contracts

- **balance-manager**: A proof-of-concept Balance Manager contract that demonstrates user balance tracking, order placement, and integration with a CLOB system
- **clob-system-component**: A proof-of-concept Central Limit Order Book (CLOB) system demonstrating order matching, price-time priority, and multi-component contract architecture
- **safe-swap**: An example atomic token swap protocol demonstrating bidirectional swaps between two parties

## Usage

These contracts are included in the workspace for testing and development purposes. They should not be deployed to production networks without thorough security review, testing, and hardening.

## Directory Structure

```
poc-contracts/
├── balance-manager/       # Balance tracking and order management
├── clob-system-component/ # Order book and matching engine
└── safe-swap/             # Atomic swap protocol
```
