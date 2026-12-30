#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#if TARGET_OS_IOS && !TARGET_OS_SIMULATOR
NS_ASSUME_NONNULL_BEGIN
#ifdef __cplusplus
extern "C" {
#endif
NSString * _Nullable JWVDWhisperSRT(NSString *model, NSData *pcm, NSProgress *progress);
#ifdef __cplusplus
}
#endif
NS_ASSUME_NONNULL_END
#endif
