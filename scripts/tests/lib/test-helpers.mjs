import assert from "node:assert/strict";
import { afterEach, beforeEach, describe as nodeDescribe, it as nodeIt, mock } from "node:test";

const ASYMMETRIC = Symbol("asymmetricMatcher");

function isObject(value) {
  return value !== null && typeof value === "object";
}

function isAsymmetric(value) {
  return isObject(value) && value[ASYMMETRIC] === true;
}

function formatMessage(base, extra) {
  return extra ? `${extra}: ${base}` : base;
}

function matchesSubset(actual, expected) {
  if (isAsymmetric(expected)) {
    return expected.match(actual);
  }
  if (Object.is(actual, expected)) {
    return true;
  }
  if (Buffer.isBuffer(actual) && Buffer.isBuffer(expected)) {
    return actual.equals(expected);
  }
  if (expected instanceof RegExp && actual instanceof RegExp) {
    return actual.source === expected.source && actual.flags === expected.flags;
  }
  if (expected instanceof Date && actual instanceof Date) {
    return actual.getTime() === expected.getTime();
  }
  if (Array.isArray(expected)) {
    if (!Array.isArray(actual) || actual.length !== expected.length) {
      return false;
    }
    return expected.every((item, index) => matchesDeepEqual(actual[index], item));
  }
  if (isObject(expected) && isObject(actual)) {
    for (const key of Object.keys(expected)) {
      if (!(key in actual)) {
        return false;
      }
      if (!matchesSubset(actual[key], expected[key])) {
        return false;
      }
    }
    return true;
  }
  return false;
}

function matchesDeepEqual(actual, expected) {
  if (isAsymmetric(expected)) {
    return expected.match(actual);
  }
  if (Object.is(actual, expected)) {
    return true;
  }
  if (Buffer.isBuffer(actual) && Buffer.isBuffer(expected)) {
    return actual.equals(expected);
  }
  if (expected instanceof RegExp && actual instanceof RegExp) {
    return actual.source === expected.source && actual.flags === expected.flags;
  }
  if (expected instanceof Date && actual instanceof Date) {
    return actual.getTime() === expected.getTime();
  }
  if (Array.isArray(actual) || Array.isArray(expected)) {
    if (!Array.isArray(actual) || !Array.isArray(expected) || actual.length !== expected.length) {
      return false;
    }
    return expected.every((item, index) => matchesDeepEqual(actual[index], item));
  }
  if (isObject(actual) && isObject(expected)) {
    const actualKeys = Object.keys(actual).filter((key) => actual[key] !== undefined);
    const expectedKeys = Object.keys(expected).filter((key) => expected[key] !== undefined);
    if (actualKeys.length !== expectedKeys.length) {
      return false;
    }
    return expectedKeys.every(
      (key) => Object.hasOwn(actual, key) && matchesDeepEqual(actual[key], expected[key]),
    );
  }
  return false;
}

function hasAsymmetric(value) {
  if (isAsymmetric(value)) return true;
  if (Array.isArray(value)) return value.some(hasAsymmetric);
  if (isObject(value) && !Buffer.isBuffer(value) && !(value instanceof Date) && !(value instanceof RegExp)) {
    return Object.values(value).some(hasAsymmetric);
  }
  return false;
}

function matchThrownError(error, matcher, message) {
  if (matcher === undefined) return;
  const text = error instanceof Error ? error.message : String(error);
  if (typeof matcher === "string") {
    assert.ok(
      text.includes(matcher),
      formatMessage(`expected error ${JSON.stringify(text)} to contain ${JSON.stringify(matcher)}`, message),
    );
    return;
  }
  if (matcher instanceof RegExp) {
    assert.match(text, matcher, message);
    return;
  }
  if (typeof matcher === "function") {
    assert.ok(
      error instanceof matcher,
      formatMessage(`expected error to be instance of ${matcher.name}`, message),
    );
    return;
  }
  assert.fail(formatMessage(`unsupported error matcher: ${String(matcher)}`, message));
}

function makeMatchers(actual, message, negated) {
  const passOrFail = (passed, detail) => {
    if (negated ? passed : !passed) {
      assert.fail(formatMessage(negated ? `did not expect: ${detail}` : detail, message));
    }
  };

  const toThrowImpl = (matcher) => {
    if (typeof actual !== "function") {
      assert.fail(formatMessage("expected a function for toThrow", message));
    }
    let threw = false;
    let caught;
    try {
      actual();
    } catch (error) {
      threw = true;
      caught = error;
    }
    if (negated) {
      if (threw) {
        assert.fail(
          formatMessage(
            `expected function not to throw, but it threw: ${caught instanceof Error ? caught.message : String(caught)}`,
            message,
          ),
        );
      }
      return;
    }
    if (!threw) {
      assert.fail(formatMessage("expected function to throw, but it did not throw", message));
    }
    matchThrownError(caught, matcher, message);
  };

  const matchers = {
    toBe(expected) {
      if (negated) {
        assert.notStrictEqual(actual, expected, message);
      } else {
        assert.strictEqual(actual, expected, message);
      }
    },
    toEqual(expected) {
      if (hasAsymmetric(expected)) {
        passOrFail(
          matchesDeepEqual(actual, expected),
          `expected ${JSON.stringify(actual)} to equal asymmetric expectation`,
        );
        return;
      }
      if (negated) {
        assert.notDeepStrictEqual(actual, expected, message);
      } else {
        assert.deepStrictEqual(actual, expected, message);
      }
    },
    toMatchObject(expected) {
      passOrFail(
        matchesSubset(actual, expected),
        `expected ${JSON.stringify(actual)} to match object ${JSON.stringify(expected)}`,
      );
    },
    toContain(expected) {
      const passed =
        typeof actual === "string"
          ? actual.includes(expected)
          : Array.isArray(actual)
            ? actual.includes(expected)
            : false;
      passOrFail(passed, `expected ${JSON.stringify(actual)} to contain ${JSON.stringify(expected)}`);
    },
    toContainEqual(expected) {
      const passed = Array.isArray(actual) && actual.some((item) => matchesDeepEqual(item, expected));
      passOrFail(passed, `expected array to contain equal item ${JSON.stringify(expected)}`);
    },
    toMatch(expected) {
      const text = String(actual ?? "");
      const passed = expected instanceof RegExp ? expected.test(text) : text.includes(String(expected));
      passOrFail(passed, `expected ${JSON.stringify(text)} to match ${String(expected)}`);
    },
    toHaveLength(expected) {
      const len = actual?.length;
      passOrFail(len === expected, `expected length ${expected}, got ${len}`);
    },
    toHaveProperty(key) {
      const passed = isObject(actual) && Object.prototype.hasOwnProperty.call(actual, key);
      passOrFail(passed, `expected object to have property ${JSON.stringify(key)}`);
    },
    toBeDefined() {
      passOrFail(actual !== undefined, "expected value to be defined");
    },
    toBeUndefined() {
      passOrFail(actual === undefined, `expected undefined, got ${JSON.stringify(actual)}`);
    },
    toBeNull() {
      passOrFail(actual === null, `expected null, got ${JSON.stringify(actual)}`);
    },
    toBeGreaterThan(expected) {
      passOrFail(typeof actual === "number" && actual > expected, `expected ${actual} > ${expected}`);
    },
    toBeLessThan(expected) {
      passOrFail(typeof actual === "number" && actual < expected, `expected ${actual} < ${expected}`);
    },
    toBeLessThanOrEqual(expected) {
      passOrFail(typeof actual === "number" && actual <= expected, `expected ${actual} <= ${expected}`);
    },
    toThrow: toThrowImpl,
    toThrowError: toThrowImpl,
    toHaveBeenCalled() {
      const count = actual?.mock?.calls?.length ?? 0;
      passOrFail(count > 0, `expected mock function to have been called, got ${count} calls`);
    },
    toHaveBeenCalledTimes(expected) {
      const count = actual?.mock?.calls?.length ?? 0;
      passOrFail(count === expected, `expected mock function to be called ${expected} times, got ${count}`);
    },
  };

  if (!negated) {
    Object.defineProperty(matchers, "not", {
      get() {
        return makeMatchers(actual, message, true);
      },
    });
    Object.defineProperty(matchers, "rejects", {
      get() {
        const checkReject = async (matcher) => {
          let rejected = false;
          let caught;
          try {
            await actual;
          } catch (error) {
            rejected = true;
            caught = error;
          }
          if (!rejected) {
            assert.fail(formatMessage("expected promise to reject, but it resolved", message));
          }
          matchThrownError(caught, matcher, message);
        };
        return {
          toThrow: checkReject,
          toThrowError: checkReject,
        };
      },
    });
  }

  return matchers;
}

export function expect(actual, message) {
  return makeMatchers(actual, message, false);
}

expect.arrayContaining = (items) => ({
  [ASYMMETRIC]: true,
  match(actual) {
    return Array.isArray(actual) && items.every((item) => actual.some((entry) => matchesDeepEqual(entry, item)));
  },
});

expect.stringContaining = (substring) => ({
  [ASYMMETRIC]: true,
  match(actual) {
    return typeof actual === "string" && actual.includes(substring);
  },
});

function formatEachTitle(template, entry) {
  if (Array.isArray(entry)) {
    let index = 0;
    return template.replace(/%[sdifjoO]/g, () => String(entry[index++]));
  }
  if (isObject(entry)) {
    return template.replace(/\$([A-Za-z0-9_]+)/g, (_, key) => String(entry[key]));
  }
  return template.replace(/%[sdifjoO]/g, String(entry));
}

function normalizeTestArgs(name, optsOrFn, maybeFnOrTimeout, defaultSkip) {
  let options = defaultSkip ? { skip: true } : {};
  let fn;
  if (typeof optsOrFn === "function") {
    fn = optsOrFn;
    if (typeof maybeFnOrTimeout === "number") {
      options = { ...options, timeout: maybeFnOrTimeout };
    }
  } else {
    options = { ...optsOrFn, ...(defaultSkip ? { skip: true } : {}) };
    fn = maybeFnOrTimeout;
  }
  return { name, options, fn };
}

function makeSuiteFn(runner, skipped = false) {
  const fn = (name, optsOrFn, maybeFnOrTimeout) => {
    const { options, fn: body } = normalizeTestArgs(name, optsOrFn, maybeFnOrTimeout, skipped);
    return runner(name, options, body);
  };
  fn.skipIf = (condition) => makeSuiteFn(runner, skipped || Boolean(condition));
  fn.each = (cases) => (template, body, timeout) => {
    for (const entry of cases) {
      const title = formatEachTitle(template, entry);
      const args = Array.isArray(entry) ? entry : [entry];
      const options = {
        ...(skipped ? { skip: true } : {}),
        ...(typeof timeout === "number" ? { timeout } : {}),
      };
      runner(title, options, () => body(...args));
    }
  };
  return fn;
}

export const describe = makeSuiteFn(nodeDescribe, false);
export const it = makeSuiteFn(nodeIt, false);
export { afterEach, beforeEach };

export function createFn(implementation) {
  return mock.fn(implementation);
}
