#define ONE 1
#define TWO 2
#define KIND 8
#define LENGTH 10
#define OPTION_HEADER (ONE << 24 | ONE << 16 | KIND << 8 | LENGTH)
#define BARE ONE << 24 | TWO
#define SHIFT_OF_SUM (ONE << TWO + 3)
#define MASK_OF_SUM (LENGTH + 1 & 7 ^ 32)
#define XOR_OF_AND (6 ^ 3 & 5 | 8)
#define SUM_OF_SHIFTS ((ONE << 2) + (ONE << 3))
#define SCALED (LENGTH % 4 * 3)
#define REMAINDER (LENGTH * 3 % 7)
#define DIFFERENCE (LENGTH - 3 - 2)
#define NESTED (ONE + (KIND | ONE << 2))
#define SAME_LEVEL (LENGTH << 2 >> 1)
#define NEGATED (~ONE & 0xff | TWO << 4)
#define MASK_OF_TEST (LENGTH == 10 & ONE)
#define CHOSEN (LENGTH > 4 ? ONE | TWO << 2 : 0)
#define CAST_THEN_OR ((unsigned int)ONE << 8 | TWO << 4)
#define CAST_OF_COMPLEMENT ((unsigned short)~ONE | TWO << 4)
