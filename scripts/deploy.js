const hre = require("hardhat");

async function main() {
  const unlockTime = Math.floor(Date.now() / 1000) + 60 * 60; // 1 hour from now
  const lockedAmount = hre.ethers.parseEther("0.001");

  const lock = await hre.ethers.deployContract("Lock", [unlockTime], {
    value: lockedAmount,
  });

  await lock.waitForDeployment();

  console.log(`Lock deployed to ${lock.target} with ${hre.ethers.formatEther(lockedAmount)} ETH locked until ${new Date(unlockTime * 1000)}`);
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
