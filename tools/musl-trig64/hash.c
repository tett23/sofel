/* Hashes the bits of musl's sin, cos and tan over the inputs of root ADR 0201.
 *
 * Usage: hash           prints the 64-bit FNV-1a hash as 16 hex digits.
 *        hash --table   prints each table input and its sin, cos and tan bits.
 *
 * build.sh renames musl's sin, cos and tan to musl_sin, musl_cos and musl_tan. */

#include <stdint.h>
#include <stdio.h>
#include <string.h>

double musl_sin(double);
double musl_cos(double);
double musl_tan(double);

#define NAN_BITS 0x7ff8000000000000ull
#define PIO2_E20 0x413921fb54442d18ull

static const uint64_t table[] = {
	0x0000000000000000ull, /* +0.0 */
	0x8000000000000000ull, /* -0.0 */
	0x3ff921fb54442d18ull, /* pi/2 */
	0xbff921fb54442d18ull, /* -pi/2 */
	0x400921fb54442d18ull, /* pi */
	0xc00921fb54442d18ull, /* -pi */
	PIO2_E20 - 2,
	PIO2_E20 - 1,
	PIO2_E20,              /* pi/2 * 2^20 */
	PIO2_E20 + 1,
	PIO2_E20 + 2,
	0x413921faffffffffull, /* top of the medium path */
	0x413921fafffffffeull,
	0x7e37e43c8800759cull, /* 1e300 */
	0x7fefffffffffffffull, /* f64::MAX */
	0x0010000000000000ull, /* f64::MIN_POSITIVE */
	0x0000000000000001ull, /* smallest subnormal */
	0x7ff0000000000000ull, /* +inf */
	0xfff0000000000000ull, /* -inf */
	NAN_BITS,              /* NaN */
};

static uint64_t state = 0x5f3a020100000001ull;

static uint64_t splitmix64(void)
{
	uint64_t z;
	state += 0x9e3779b97f4a7c15ull;
	z = state;
	z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
	z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
	return z ^ (z >> 31);
}

static uint64_t bits(double x)
{
	uint64_t u;
	memcpy(&u, &x, sizeof u);
	return x != x ? NAN_BITS : u;
}

static double value(uint64_t u)
{
	double x;
	memcpy(&x, &u, sizeof x);
	return x;
}

static uint64_t hash = 0xcbf29ce484222325ull;

static void mix(uint64_t u)
{
	int i;
	for (i = 0; i < 8; i++) {
		hash ^= (u >> (8 * i)) & 0xff;
		hash *= 0x100000001b3ull;
	}
}

static void mix_input(double x)
{
	mix(bits(musl_sin(x)));
	mix(bits(musl_cos(x)));
	mix(bits(musl_tan(x)));
}

int main(int argc, char **argv)
{
	size_t i;
	int n;

	if (argc > 1 && strcmp(argv[1], "--table") == 0) {
		for (i = 0; i < sizeof table / sizeof table[0]; i++) {
			double x = value(table[i]);
			printf("%016llx %016llx %016llx %016llx\n",
				(unsigned long long)table[i],
				(unsigned long long)bits(musl_sin(x)),
				(unsigned long long)bits(musl_cos(x)),
				(unsigned long long)bits(musl_tan(x)));
		}
		return 0;
	}
	for (i = 0; i < sizeof table / sizeof table[0]; i++)
		mix_input(value(table[i]));
	for (n = 0; n < 100000; n++) {
		double u = (double)(splitmix64() >> 11) * 0x1p-53;
		mix_input(-1e6 + u * 2e6);
	}
	for (n = 0; n < 100000; n++) {
		uint64_t r = splitmix64();
		uint64_t s = splitmix64();
		uint64_t exponent = 0x412 + s % 0x3d2;
		mix_input(value((r & 0x000fffffffffffffull) | (exponent << 52)
			| (r & 0x8000000000000000ull)));
	}
	printf("%016llx\n", (unsigned long long)hash);
	return 0;
}
