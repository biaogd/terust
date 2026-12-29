// Bun resolves the server build by default. Use the CLI's reactive client for model tests.
import { mock } from "bun:test";
import * as client from "solid-js/dist/solid.js";
mock.module("solid-js", () => client);
