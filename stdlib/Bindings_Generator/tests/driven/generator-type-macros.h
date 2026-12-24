typedef struct Handle_Record { int value; } Handle_Record;
typedef unsigned int Word;

/* What a call reports. */
#define Status int
#define Truth unsigned char
#define Handle Handle_Record *
#define Cell Word
#define s32 int
#define READ_ONLY const
#define PLAIN_STRUCT struct
#define LIMIT 12

Status handle_open(Handle handle, Truth quick);
