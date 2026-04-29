//! Asset utilities for the Balance Manager contract
//!
//! This module provides utilities for resolving token holders based on asset contracts,
//! reducing code duplication across deposit, withdraw, get_balance, and send_order methods.

use crate::balance_manager_errors::BalanceManagerError;
use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
use genie::{GvmContract, Result};

/// Represents the type of asset (base or quote)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetType {
    /// Base asset (e.g., BTC in a BTC/USD pair)
    Base,
    /// Quote asset (e.g., USD in a BTC/USD pair)
    Quote,
}

/// Configuration containing resolved asset contracts and token holders
#[derive(Debug, Clone, Copy)]
pub struct AssetConfig {
    /// The base asset contract
    pub base_asset: GvmContract,
    /// The quote asset contract
    pub quote_asset: GvmContract,
    /// The base token holder
    pub base_token_holder: ft_impl::Holder,
    /// The quote token holder
    pub quote_token_holder: ft_impl::Holder,
}

/// Validates that base and quote assets are configured and returns them
///
/// # Arguments
///
/// * `base_asset` - Optional base asset contract
/// * `quote_asset` - Optional quote asset contract
///
/// # Returns
///
/// A tuple of (base_asset, quote_asset) if both are configured
///
/// # Errors
///
/// Returns error if either asset is not set
pub fn validate_assets_configured(
    base_asset: Option<GvmContract>,
    quote_asset: Option<GvmContract>,
) -> Result<(GvmContract, GvmContract)> {
    let base = base_asset.ok_or_else(|| BalanceManagerError::AssetNotSet {
        asset_name: "Base".into(),
    })?;
    let quote = quote_asset.ok_or_else(|| BalanceManagerError::AssetNotSet {
        asset_name: "Quote".into(),
    })?;
    Ok((base, quote))
}

/// Validates that token holders are installed and returns them
///
/// # Arguments
///
/// * `base_token_holder` - Optional base token holder
/// * `quote_token_holder` - Optional quote token holder
///
/// # Returns
///
/// A tuple of (base_token_holder, quote_token_holder) if both are installed
///
/// # Errors
///
/// Returns error if either holder is not installed
pub fn validate_holders_installed(
    base_token_holder: Option<ft_impl::Holder>,
    quote_token_holder: Option<ft_impl::Holder>,
) -> Result<(ft_impl::Holder, ft_impl::Holder)> {
    let base = base_token_holder.ok_or_else(|| BalanceManagerError::HolderNotInstalled {
        holder_name: "Base token".into(),
    })?;
    let quote = quote_token_holder.ok_or_else(|| BalanceManagerError::HolderNotInstalled {
        holder_name: "Quote token".into(),
    })?;
    Ok((base, quote))
}

/// Builds an AssetConfig from optional values, validating all are present
///
/// # Arguments
///
/// * `base_asset` - Optional base asset contract
/// * `quote_asset` - Optional quote asset contract
/// * `base_token_holder` - Optional base token holder
/// * `quote_token_holder` - Optional quote token holder
///
/// # Returns
///
/// An AssetConfig with all validated values
///
/// # Errors
///
/// Returns error if any value is not configured
pub fn build_asset_config(
    base_asset: Option<GvmContract>,
    quote_asset: Option<GvmContract>,
    base_token_holder: Option<ft_impl::Holder>,
    quote_token_holder: Option<ft_impl::Holder>,
) -> Result<AssetConfig> {
    let (validated_base_asset, validated_quote_asset) =
        validate_assets_configured(base_asset, quote_asset)?;
    let (validated_base_token_holder, validated_quote_token_holder) =
        validate_holders_installed(base_token_holder, quote_token_holder)?;

    Ok(AssetConfig {
        base_asset: validated_base_asset,
        quote_asset: validated_quote_asset,
        base_token_holder: validated_base_token_holder,
        quote_token_holder: validated_quote_token_holder,
    })
}

/// Resolves which token holder to use for a given asset contract
///
/// # Arguments
///
/// * `config` - The asset configuration
/// * `asset_contract` - The asset contract to resolve
///
/// # Returns
///
/// A tuple of (token_holder, asset_type) for the given asset
///
/// # Errors
///
/// Returns error if the asset contract doesn't match base or quote
pub fn resolve_token_holder(
    config: &AssetConfig,
    asset_contract: GvmContract,
) -> Result<(ft_impl::Holder, AssetType)> {
    if asset_contract == config.base_asset {
        Ok((config.base_token_holder, AssetType::Base))
    } else if asset_contract == config.quote_asset {
        Ok((config.quote_token_holder, AssetType::Quote))
    } else {
        Err(BalanceManagerError::InvalidAsset { asset_contract }.into())
    }
}
