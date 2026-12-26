/**
 * A write contract with none of its fields left out, for the body of a PUT.
 *
 * A PUT replaces the whole row, and the server reads a field left out as cleared. The contract types
 * such a field as optional, so without this a body that forgets one compiles and erases it. A field
 * may still be `undefined`; it only has to be named.
 *
 * `Kept` names the fields left out on purpose: those the server keeps as they are when absent.
 */
export type EveryField<T, Kept extends keyof T = never> = {
  [K in keyof Required<Omit<T, Kept>>]: K extends keyof T ? T[K] : never;
} & Pick<Partial<T>, Kept>;
