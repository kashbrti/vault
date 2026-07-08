// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {Vault} from "../src/Vault.sol";

contract VaultTest is Test {
    Vault public vault;

    address public alice = makeAddr("alice");
    address public bob = makeAddr("bob");

    function setUp() public {
        vault = new Vault();
        vm.deal(alice, 10 ether);
        vm.deal(bob, 10 ether);
    }

    function test_DepositCreditsSenderBalance() public {
        vm.prank(alice);
        vault.deposit{value: 1 ether}();

        assertEq(vault.balanceOf(alice), 1 ether);
        assertEq(address(vault).balance, 1 ether);
    }

    function test_DepositRevertsOnZeroValue() public {
        vm.prank(alice);
        vm.expectRevert(Vault.ZeroAmount.selector);
        vault.deposit{value: 0}();
    }

    function test_DepositEmitsEvent() public {
        vm.prank(alice);
        vm.expectEmit(true, false, false, true);
        emit Vault.Deposited(alice, 1 ether);
        vault.deposit{value: 1 ether}();
    }

    function test_WithdrawReturnsFundsToSender() public {
        vm.startPrank(alice);
        vault.deposit{value: 2 ether}();

        uint256 balanceBefore = alice.balance;
        vault.withdraw(1 ether);
        vm.stopPrank();

        assertEq(alice.balance, balanceBefore + 1 ether);
        assertEq(vault.balanceOf(alice), 1 ether);
    }

    function test_WithdrawRevertsOnZeroAmount() public {
        vm.prank(alice);
        vm.expectRevert(Vault.ZeroAmount.selector);
        vault.withdraw(0);
    }

    function test_WithdrawRevertsWhenInsufficientBalance() public {
        vm.startPrank(alice);
        vault.deposit{value: 1 ether}();

        vm.expectRevert(abi.encodeWithSelector(Vault.InsufficientBalance.selector, 2 ether, 1 ether));
        vault.withdraw(2 ether);
        vm.stopPrank();
    }

    function test_BalancesAreIsolatedPerAccount() public {
        vm.prank(alice);
        vault.deposit{value: 1 ether}();

        vm.prank(bob);
        vault.deposit{value: 3 ether}();

        assertEq(vault.balanceOf(alice), 1 ether);
        assertEq(vault.balanceOf(bob), 3 ether);
    }

    function test_PlainTransferIsTreatedAsDeposit() public {
        vm.prank(alice);
        (bool success, ) = address(vault).call{value: 1 ether}("");

        assertTrue(success);
        assertEq(vault.balanceOf(alice), 1 ether);
    }

    function testFuzz_DepositThenWithdrawFullAmount(uint96 amount) public {
        vm.assume(amount > 0);
        vm.deal(alice, amount);

        vm.startPrank(alice);
        vault.deposit{value: amount}();
        vault.withdraw(amount);
        vm.stopPrank();

        assertEq(vault.balanceOf(alice), 0);
        assertEq(address(vault).balance, 0);
    }
}
