#ifndef _MUSL_TRIG64_ENDIAN_H
#define _MUSL_TRIG64_ENDIAN_H

/* Replaces <endian.h> for libm.h: takes the byte order from the compiler. */

#ifndef __BYTE_ORDER
#define __BYTE_ORDER __BYTE_ORDER__
#endif
#ifndef __LITTLE_ENDIAN
#define __LITTLE_ENDIAN __ORDER_LITTLE_ENDIAN__
#endif
#ifndef __BIG_ENDIAN
#define __BIG_ENDIAN __ORDER_BIG_ENDIAN__
#endif

#endif
