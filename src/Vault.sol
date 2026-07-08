// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

/// @title Vault
/// @notice A minimal ETH vault where users can deposit and withdraw their own funds.
contract Vault {
    mapping(address => uint256) private balances;

    event Deposited(address indexed account, uint256 amount);
    event Withdrawn(address indexed account, uint256 amount);

    error ZeroAmount();
    error InsufficientBalance(uint256 requested, uint256 available);
    error TransferFailed();

    /// @notice Deposit ETH into the vault, crediting the sender's balance.
    function deposit() public payable {
        if (msg.value == 0) revert ZeroAmount();
        balances[msg.sender] += msg.value;
        emit Deposited(msg.sender, msg.value);
    }

    /// @notice Withdraw a specific amount of ETH from the sender's balance.
    /// @param amount The amount of wei to withdraw.
    function withdraw(uint256 amount) public {
        if (amount == 0) revert ZeroAmount();

        uint256 balance = balances[msg.sender];
        if (amount > balance) revert InsufficientBalance(amount, balance);

        balances[msg.sender] = balance - amount;

        (bool success, ) = payable(msg.sender).call{value: amount}("");
        if (!success) revert TransferFailed();

        emit Withdrawn(msg.sender, amount);
    }

    /// @notice Returns the deposited balance of `account`.
    function balanceOf(address account) public view returns (uint256) {
        return balances[account];
    }

    /// @notice Allows the contract to receive plain ETH transfers as deposits.
    receive() external payable {
        deposit();
    }
}
