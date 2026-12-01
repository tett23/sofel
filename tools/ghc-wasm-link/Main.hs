{-# LANGUAGE ForeignFunctionInterface #-}

-- | ADR 0105: a program that calls sofel's C ABI (crates/sofel-capi)
-- through the FFI, for run.sh to link with the GHC wasm toolchain and run
-- with wasmtime. It writes what the calls return to standard output, which
-- run.sh compares with expected.txt. It uses base only.
module Main (main) where

import Data.Bits (xor)
import Data.Char (ord)
import Data.Int (Int32, Int64)
import Data.Word (Word16, Word32, Word64, Word8)
import Foreign.C.String (CString, withCStringLen)
import Foreign.C.Types (CSize (..))
import Foreign.Marshal.Alloc (alloca, allocaBytes)
import Foreign.Marshal.Array (allocaArray, peekArray, withArrayLen)
import Foreign.Ptr (Ptr, nullPtr)
import Foreign.Storable (peek, peekByteOff, poke, pokeByteOff, sizeOf)
import Numeric (showHex)

data Font

data Buffer

data Plan

data Input

foreign import ccall unsafe "sofel_font_create"
  fontCreate :: Ptr Word8 -> CSize -> Word32 -> Ptr Int32 -> IO (Ptr Font)

foreign import ccall unsafe "sofel_font_destroy"
  fontDestroy :: Ptr Font -> IO ()

foreign import ccall unsafe "sofel_font_units_per_em"
  fontUnitsPerEm :: Ptr Font -> Ptr Word16 -> IO Int32

foreign import ccall unsafe "sofel_font_nominal_glyph"
  fontNominalGlyph :: Ptr Font -> Word32 -> Ptr Word32 -> IO Int32

foreign import ccall unsafe "sofel_buffer_create"
  bufferCreate :: IO (Ptr Buffer)

foreign import ccall unsafe "sofel_buffer_destroy"
  bufferDestroy :: Ptr Buffer -> IO ()

foreign import ccall unsafe "sofel_buffer_add_utf8"
  bufferAddUtf8 :: Ptr Buffer -> CString -> CSize -> CSize -> CSize -> IO Int32

-- The segments (sofel_segment_t) are passed by pointer.
foreign import ccall unsafe "sofel_segment_guess"
  segmentGuess :: CString -> CSize -> Ptr Segment -> Ptr () -> Ptr Segment -> IO Int32

foreign import ccall unsafe "sofel_shape_plan_create"
  planCreate :: Ptr Font -> Ptr () -> Ptr Segment -> Ptr () -> CSize -> Ptr Int32 -> IO (Ptr Plan)

foreign import ccall unsafe "sofel_shape_plan_destroy"
  planDestroy :: Ptr Plan -> IO ()

foreign import ccall unsafe "sofel_shape"
  shape :: Ptr Font -> Ptr () -> Ptr () -> Ptr Plan -> Ptr Buffer -> IO Int32

foreign import ccall unsafe "sofel_buffer_glyphs"
  bufferGlyphs ::
    Ptr Buffer -> Ptr Word32 -> Ptr Word32 -> Ptr Word32 -> Ptr Int32 -> CSize -> IO Int64

foreign import ccall unsafe "sofel_subset_input_create"
  inputCreate :: Ptr (Ptr Input) -> IO Int32

foreign import ccall unsafe "sofel_subset_input_destroy"
  inputDestroy :: Ptr Input -> IO ()

foreign import ccall unsafe "sofel_subset_input_set_add"
  inputSetAdd :: Ptr Input -> Word32 -> Word32 -> IO Int32

foreign import ccall unsafe "sofel_subset_input_set_flags"
  inputSetFlags :: Ptr Input -> Word32 -> IO Int32

-- The bytes (sofel_bytes_t) are passed by pointer.
foreign import ccall unsafe "sofel_subset"
  subset :: Ptr Font -> Ptr Input -> Ptr Bytes -> IO Int32

foreign import ccall unsafe "sofel_bytes_destroy"
  bytesDestroy :: Ptr Bytes -> IO ()

-- sofel_segment_t: int32_t direction, uint32_t script, then a pointer.
data Segment

segmentSize, segmentLanguage :: Int
segmentLanguage = 8
segmentSize = segmentLanguage + pointerSize

-- sofel_bytes_t: a pointer, then a size_t.
data Bytes

bytesSize, bytesLen :: Int
bytesLen = pointerSize
bytesSize = bytesLen + sizeOf (0 :: CSize)

pointerSize :: Int
pointerSize = sizeOf (nullPtr :: Ptr ())

subsetSetGlyphs, subsetFlagsRetainGids :: Word32
subsetSetGlyphs = 0
subsetFlagsRetainGids = 0x2

main :: IO ()
main = withArrayLen fontData $ \len bytes -> alloca $ \err -> do
  poke err 12345
  font <- fontCreate bytes (fromIntegral len) 0 err
  e <- peek err
  putStrLn ("font_create " ++ show e ++ " " ++ show (font /= nullPtr))
  unitsPerEm font
  mapM_ (nominalGlyph font) "AB?"
  shapeText font "AB"
  subsetGlyph font 1
  fontDestroy font

unitsPerEm :: Ptr Font -> IO ()
unitsPerEm font = alloca $ \upem -> do
  status <- fontUnitsPerEm font upem
  value <- peek upem
  putStrLn ("units_per_em " ++ show status ++ " " ++ show value)

nominalGlyph :: Ptr Font -> Char -> IO ()
nominalGlyph font c = alloca $ \glyph -> do
  poke glyph 12345
  status <- fontNominalGlyph font (fromIntegral (ord c)) glyph
  value <- peek glyph
  putStrLn ("nominal_glyph U+" ++ hex4 (ord c) ++ " " ++ show status ++ " " ++ show value)
  where
    hex4 n = let s = showHex n "" in replicate (4 - length s) '0' ++ s

-- One shaping, as ADR 0015's order of calls: a buffer, the text, the
-- segment guessed from it, a plan, sofel_shape and the glyphs.
shapeText :: Ptr Font -> String -> IO ()
shapeText font text = withCStringLen text $ \(str, len) -> do
  buffer <- bufferCreate
  added <- bufferAddUtf8 buffer str (fromIntegral len) 0 (fromIntegral len)
  putStrLn ("buffer_add_utf8 " ++ show added)
  allocaBytes segmentSize $ \input -> allocaBytes segmentSize $ \segment -> alloca $ \err -> do
    pokeByteOff input 0 (0 :: Int32)
    pokeByteOff input 4 (0 :: Word32)
    pokeByteOff input segmentLanguage (nullPtr :: Ptr ())
    guessed <- segmentGuess str (fromIntegral len) input nullPtr segment
    direction <- peekByteOff segment 0 :: IO Int32
    script <- peekByteOff segment 4 :: IO Word32
    putStrLn ("segment_guess " ++ show guessed ++ " " ++ show direction ++ " " ++ tag script)
    poke err 12345
    plan <- planCreate font nullPtr segment nullPtr 0 err
    e <- peek err
    putStrLn ("shape_plan_create " ++ show e ++ " " ++ show (plan /= nullPtr))
    shaped <- shape font nullPtr nullPtr plan buffer
    putStrLn ("shape " ++ show shaped)
    glyphs buffer 4
    planDestroy plan
  bufferDestroy buffer

glyphs :: Ptr Buffer -> Int -> IO ()
glyphs buffer capacity =
  allocaArray capacity $ \gids -> allocaArray capacity $ \clusters ->
    allocaArray capacity $ \flags -> allocaArray (4 * capacity) $ \positions -> do
      count <- bufferGlyphs buffer gids clusters flags positions (fromIntegral capacity)
      putStrLn ("buffer_glyphs " ++ show count)
      let n = fromIntegral (max 0 (min count (fromIntegral capacity)))
      line "glyphs" =<< peekArray n gids
      line "clusters" =<< peekArray n clusters
      line "flags" =<< peekArray n flags
      line "positions" =<< peekArray (4 * n) positions
  where
    line :: (Show a) => String -> [a] -> IO ()
    line name values = putStrLn (unwords (name : map show values))

-- Golem's subsetting (sofel.h): the glyph, with the glyph ids retained.
subsetGlyph :: Ptr Font -> Word32 -> IO ()
subsetGlyph font glyph = alloca $ \slot -> do
  created <- inputCreate slot
  input <- peek slot
  added <- inputSetAdd input subsetSetGlyphs glyph
  flagged <- inputSetFlags input subsetFlagsRetainGids
  putStrLn ("subset_input " ++ unwords (map show [created, added, flagged]))
  allocaBytes bytesSize $ \out -> do
    pokeByteOff out 0 (nullPtr :: Ptr Word8)
    pokeByteOff out bytesLen (0 :: CSize)
    status <- subset font input out
    dat <- peekByteOff out 0 :: IO (Ptr Word8)
    len <- peekByteOff out bytesLen :: IO CSize
    bytes <- if dat == nullPtr then pure [] else peekArray (fromIntegral len) dat
    putStrLn ("subset " ++ show status ++ " " ++ show len ++ " " ++ fnv1a bytes)
    bytesDestroy out
  inputDestroy input

-- The 64-bit FNV-1a hash, in hexadecimal.
fnv1a :: [Word8] -> String
fnv1a = hex16 . foldl step 0xcbf29ce484222325
  where
    step :: Word64 -> Word8 -> Word64
    step h b = (h `xor` fromIntegral b) * 0x100000001b3
    hex16 h = let s = showHex h "" in replicate (16 - length s) '0' ++ s

tag :: Word32 -> String
tag t = map (toEnum . fromIntegral . byte) [24, 16, 8, 0]
  where
    byte :: Int -> Word32
    byte shift = (t `div` (2 ^ shift)) `mod` 256

-- The font of crates/sofel-capi/tests/c/fixture.h (font_data), which
-- crates/sofel-capi/tests/fixture.rs builds with ADR 0007's sfnt builder.
fontData :: [Word8]
fontData =
  [ 0x00, 0x01, 0x00, 0x00, 0x00, 0x07, 0x00, 0x40, 0x00, 0x02, 0x00, 0x30
  , 0x63, 0x6d, 0x61, 0x70, 0x34, 0xa8, 0x01, 0xdf, 0x00, 0x00, 0x00, 0x7c
  , 0x00, 0x00, 0x00, 0x5a, 0x67, 0x6c, 0x79, 0x66, 0xa4, 0x24, 0x76, 0xe1
  , 0x00, 0x00, 0x00, 0xd8, 0x00, 0x00, 0x00, 0x9e, 0x68, 0x65, 0x61, 0x64
  , 0xce, 0x3c, 0x60, 0x3e, 0x00, 0x00, 0x01, 0x78, 0x00, 0x00, 0x00, 0x36
  , 0x68, 0x68, 0x65, 0x61, 0x07, 0xab, 0x03, 0xcd, 0x00, 0x00, 0x01, 0xb0
  , 0x00, 0x00, 0x00, 0x24, 0x68, 0x6d, 0x74, 0x78, 0x0e, 0x7e, 0x00, 0x00
  , 0x00, 0x00, 0x01, 0xd4, 0x00, 0x00, 0x00, 0x1c, 0x6c, 0x6f, 0x63, 0x61
  , 0x00, 0x8c, 0x00, 0xb2, 0x00, 0x00, 0x01, 0xf0, 0x00, 0x00, 0x00, 0x10
  , 0x6d, 0x61, 0x78, 0x70, 0x00, 0x07, 0x50, 0x00, 0x00, 0x00, 0x02, 0x00
  , 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x05
  , 0x00, 0x00, 0x00, 0x14, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3a
  , 0x00, 0x0e, 0x00, 0x00, 0x00, 0x26, 0x00, 0x00, 0x00, 0x01, 0x00, 0xfe
  , 0x00, 0x00, 0x00, 0x00, 0x15, 0x00, 0x00, 0x00, 0x1d, 0x00, 0x00, 0x00
  , 0x01, 0x00, 0x00, 0x42, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x41
  , 0x00, 0x03, 0x00, 0x04, 0x00, 0x20, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04
  , 0x00, 0x01, 0x00, 0x00, 0x00, 0x46, 0xff, 0xff, 0x00, 0x00, 0x00, 0x41
  , 0xff, 0xff, 0xff, 0xc0, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
  , 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x01, 0xf4, 0x03, 0x84, 0x00, 0x04
  , 0x00, 0x08, 0x00, 0x00, 0x31, 0x11, 0x36, 0x17, 0x11, 0x25, 0x36, 0x32
  , 0x17, 0xfa, 0xfa, 0xfe, 0x70, 0x64, 0x64, 0x64, 0x02, 0xbc, 0xc8, 0xc8
  , 0xfd, 0x44, 0x64, 0xc8, 0xc8, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00
  , 0x02, 0x58, 0x02, 0x58, 0x00, 0x03, 0x00, 0x07, 0x00, 0x00, 0x71, 0x11
  , 0x21, 0x11, 0x27, 0x11, 0x21, 0x11, 0x01, 0x90, 0xc8, 0x01, 0x90, 0x01
  , 0x90, 0xfe, 0x70, 0xc8, 0x01, 0x90, 0xfe, 0x70, 0xff, 0xff, 0x00, 0x00
  , 0x00, 0x00, 0x04, 0xb0, 0x03, 0x84, 0x00, 0x22, 0x00, 0x01, 0x00, 0x00
  , 0x00, 0x03, 0x00, 0x02, 0x02, 0x58, 0x00, 0x64, 0x00, 0x01, 0x00, 0x00
  , 0x00, 0x00, 0x01, 0xf4, 0x02, 0xbc, 0x00, 0x02, 0x00, 0x00, 0xff, 0xff
  , 0x00, 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x64, 0x00, 0x02, 0x00, 0x05
  , 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64, 0x75, 0x30
  , 0x00, 0x03, 0x00, 0x00, 0x31, 0x11, 0x33, 0x11, 0x64, 0x75, 0x30, 0x8a
  , 0xd0, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x80, 0x00
  , 0x00, 0x00, 0x00, 0x00, 0x5f, 0x0f, 0x3c, 0xf5, 0x00, 0x0b, 0x03, 0xe8
  , 0x00, 0x00, 0x00, 0x00, 0xb2, 0xd0, 0x5e, 0x00, 0x00, 0x00, 0x00, 0x00
  , 0xb8, 0xc6, 0x3f, 0x00, 0xff, 0xce, 0xff, 0x38, 0x03, 0xb6, 0x03, 0x20
  , 0x00, 0x01, 0x00, 0x09, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
  , 0x00, 0x01, 0x00, 0x00, 0x03, 0x20, 0xff, 0x38, 0x00, 0x5a, 0x04, 0xb0
  , 0xff, 0xe2, 0xff, 0xd8, 0x04, 0x4c, 0x00, 0x01, 0x00, 0x00, 0x00, 0x05
  , 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07
  , 0x01, 0xf4, 0x00, 0x00, 0x01, 0xfe, 0x00, 0x00, 0x02, 0x08, 0x00, 0x00
  , 0x02, 0x12, 0x00, 0x00, 0x02, 0x1c, 0x00, 0x00, 0x02, 0x26, 0x00, 0x00
  , 0x02, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x15, 0x00, 0x28
  , 0x00, 0x34, 0x00, 0x3b, 0x00, 0x43, 0x00, 0x4f, 0x00, 0x00, 0x50, 0x00
  , 0x00, 0x07, 0x00, 0x00
  ]
