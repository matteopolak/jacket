// A fast 128-bit multiplicative generator for non-cryptographic random numbers.
//
// Every procedure comes in two forms: one that takes a `*Random_State` of your own and one without a state
// that uses `context.random_state` (the module adds that field to the context, so each thread and each context
// copy has its own stream). The sequence is fully determined by the seed. A context that is never seeded
// starts from the same state every run, so seed from the clock when runs should differ. Nothing here is
// suitable for cryptography, and a state must not be shared between threads without a lock.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 2024);
// roll := random_get(*state) % 6 + 1;
// assert(roll >= 1 && roll <= 6);
//
// chance := random_get_zero_to_one_open(*state);
// assert(chance >= 0 && chance < 1);
// ```

#scope_file
#load "mcg.jai";
