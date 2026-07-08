const { expect } = require("chai");
const { loadFixture } = require("@nomicfoundation/hardhat-toolbox/network-helpers");
const { time } = require("@nomicfoundation/hardhat-toolbox/network-helpers");

describe("Lock", function () {
  async function deployLockFixture() {
    const unlockTime = (await time.latest()) + 60 * 60; // 1 hour from now
    const lockedAmount = 1_000_000_000n;

    const [owner, otherAccount] = await ethers.getSigners();

    const Lock = await ethers.getContractFactory("Lock");
    const lock = await Lock.deploy(unlockTime, { value: lockedAmount });

    return { lock, unlockTime, lockedAmount, owner, otherAccount };
  }

  it("should set the right unlockTime and owner", async function () {
    const { lock, unlockTime, owner } = await loadFixture(deployLockFixture);

    expect(await lock.unlockTime()).to.equal(unlockTime);
    expect(await lock.owner()).to.equal(owner.address);
  });

  it("should revert withdrawals before unlockTime", async function () {
    const { lock } = await loadFixture(deployLockFixture);

    await expect(lock.withdraw()).to.be.revertedWith("You can't withdraw yet");
  });

  it("should allow the owner to withdraw after unlockTime", async function () {
    const { lock, unlockTime, lockedAmount } = await loadFixture(deployLockFixture);

    await time.increaseTo(unlockTime);

    await expect(lock.withdraw()).to.changeEtherBalances(
      [lock, await ethers.provider.getSigner(0)],
      [-lockedAmount, lockedAmount]
    );
  });
});
