import { describe, expect, it } from "vitest";
import type { PackagingEnvironmentProfile } from "../types";
import {
  environmentOptionLabel,
  mergeSessionEnvironmentArgs,
  orderedEnvironmentNames,
  resolveSessionEnvironment,
} from "./sessionEnvironment";

const profiles: Record<string, PackagingEnvironmentProfile> = {
  prod: {
    flavor: "",
    target: "",
    apiBaseUrl: "",
    dartDefines: "ENV=prod",
  },
  qa: {
    flavor: "qa",
    target: "lib/main_qa.dart",
    apiBaseUrl: "https://qa.example.com",
    dartDefines: "ENV=qa\nFEATURE_FLAG=true",
  },
};

describe("session environment", () => {
  it("orders known environments and exposes readable labels", () => {
    expect(orderedEnvironmentNames({ custom: profiles.qa, ...profiles })).toEqual([
      "prod",
      "qa",
      "custom",
    ]);
    expect(environmentOptionLabel("prod")).toBe("生产 (prod)");
    expect(environmentOptionLabel("qa")).toBe("测试 (qa)");
    expect(environmentOptionLabel("staging")).toBe("预发布 (staging)");
  });

  it("resolves a complete environment profile into startup values", () => {
    expect(resolveSessionEnvironment("qa", profiles)).toEqual({
      name: "qa",
      profile: profiles.qa,
      target: "lib/main_qa.dart",
      args: [
        "--flavor",
        "qa",
        "--dart-define=ENV=qa",
        "--dart-define=FEATURE_FLAG=true",
        "--dart-define=API_BASE_URL=https://qa.example.com",
      ],
    });
  });

  it("overrides conflicting manual flags and defines with the selected environment", () => {
    expect(
      mergeSessionEnvironmentArgs(
        [
          "--verbose",
          "--flavor",
          "manual",
          "--target",
          "lib/manual.dart",
          "--dart-define=ENV=manual",
          "--dart-define",
          "FEATURE_FLAG=false",
          "--dart-define=KEEP=yes",
        ],
        profiles,
        "qa",
      ),
    ).toEqual([
      "--verbose",
      "--dart-define=KEEP=yes",
      "--flavor",
      "qa",
      "--dart-define=ENV=qa",
      "--dart-define=FEATURE_FLAG=true",
      "--dart-define=API_BASE_URL=https://qa.example.com",
    ]);
  });

  it("leaves manual arguments untouched when no environment is selected", () => {
    const toolArgs = ["--flavor", "manual", "--dart-define=ENV=dev"];
    expect(mergeSessionEnvironmentArgs(toolArgs, profiles, "")).toEqual(toolArgs);
  });
});
