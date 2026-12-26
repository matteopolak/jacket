/* Flags of a signed type, which is what Microsoft's compiler makes every C enum. */
enum win_flags : int { WF_A = 1, WF_B = 2, WF_C = 4 };
enum win_high : int { WH_A = 1, WH_B = 2, WH_C = 4, WH_TOP = -2147483647 - 1 };
enum win_mode : int { WM_OFF = 0, WM_ON = 1, WM_AUTO = 5 };
enum marked : int { MK_ONE = 1, MK_SEVEN = 7 };
