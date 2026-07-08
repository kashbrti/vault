// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Script, console} from "forge-std/Script.sol";
import {Vault} from "../src/Vault.sol";

/// @notice Deploys Vault. Works against a local Anvil node or any configured
/// network (e.g. sepolia) via `forge script`.
contract DeployScript is Script {
    function run() public returns (Vault vault) {
        uint256 deployerPrivateKey = vm.envUint("PRIVATE_KEY");

        vm.startBroadcast(deployerPrivateKey);
        vault = new Vault();
        vm.stopBroadcast();

        console.log("Vault deployed to:", address(vault));
    }
}
