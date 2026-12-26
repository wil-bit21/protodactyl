module.exports = {
  projects: [
    {
      displayName: "native",
      preset: "jest-expo",
      testMatch: ["<rootDir>/tests/harness.test.tsx", "<rootDir>/tests/structural.test.tsx"],
    },
    {
      displayName: "web",
      preset: "jest-expo/web",
      testMatch: ["<rootDir>/tests/state.test.tsx"],
    },
  ],
};
