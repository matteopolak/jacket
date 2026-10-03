#define LIMIT 70000
#define CAPPED (LIMIT <= 0xffff ? LIMIT : 0xffff)
#define PICKED ((LIMIT > 10) ? (LIMIT / 2) : 0)
