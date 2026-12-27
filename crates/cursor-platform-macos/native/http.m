#import <Foundation/Foundation.h>
#include <dispatch/dispatch.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

@interface FFCURLDelegate : NSObject <NSURLSessionDataDelegate>
@property NSUInteger maxBytes;
@property NSMutableData *data;
@property NSInteger statusCode;
@property NSError *error;
@property dispatch_semaphore_t done;
@end

@implementation FFCURLDelegate
- (instancetype)initWithMaxBytes:(NSUInteger)maxBytes semaphore:(dispatch_semaphore_t)semaphore {
    self = [super init];
    if (self) {
        _maxBytes = maxBytes;
        _data = [NSMutableData data];
        _done = semaphore;
    }
    return self;
}

- (void)URLSession:(NSURLSession *)session
          dataTask:(NSURLSessionDataTask *)task
didReceiveResponse:(NSURLResponse *)response
 completionHandler:(void (^)(NSURLSessionResponseDisposition))completionHandler {
    NSHTTPURLResponse *http = (NSHTTPURLResponse *)response;
    self.statusCode = http.statusCode;
    if (self.statusCode < 200 || self.statusCode > 299) {
        self.error = [NSError errorWithDomain:@"FilideFluctusCursor.HTTP"
                                          code:self.statusCode
                                      userInfo:@{NSLocalizedDescriptionKey:
                                                     [NSString stringWithFormat:@"HTTP %ld", (long)self.statusCode]}];
        completionHandler(NSURLSessionResponseCancel);
        return;
    }
    completionHandler(NSURLSessionResponseAllow);
}

- (void)URLSession:(NSURLSession *)session
          dataTask:(NSURLSessionDataTask *)task
    didReceiveData:(NSData *)data {
    if (self.data.length > self.maxBytes || data.length > self.maxBytes - self.data.length) {
        self.error = [NSError errorWithDomain:@"FilideFluctusCursor.HTTP"
                                          code:413
                                      userInfo:@{NSLocalizedDescriptionKey:
                                                     [NSString stringWithFormat:@"response exceeded limit (%lu bytes)", (unsigned long)self.maxBytes]}];
        [task cancel];
        return;
    }
    [self.data appendData:data];
}

- (void)URLSession:(NSURLSession *)session
              task:(NSURLSessionTask *)task
didCompleteWithError:(NSError *)error {
    if (error && !self.error) self.error = error;
    dispatch_semaphore_signal(self.done);
}
@end

static char *ffc_error_copy(NSString *message) {
    const char *utf8 = message.UTF8String ?: "HTTPS request failed";
    char *copy = strdup(utf8);
    return copy;
}

uint8_t *ffc_http_get_bytes(const char *url_utf8, size_t max_bytes,
                            size_t *out_len, char **out_error) {
    if (out_len) *out_len = 0;
    if (out_error) *out_error = NULL;
    if (!url_utf8 || max_bytes == 0) {
        if (out_error) *out_error = ffc_error_copy(@"invalid HTTPS request");
        return NULL;
    }
    @autoreleasepool {
        NSString *urlString = [NSString stringWithUTF8String:url_utf8];
        NSURL *url = [NSURL URLWithString:urlString];
        if (!url || ![url.scheme.lowercaseString isEqualToString:@"https"]) {
            if (out_error) *out_error = ffc_error_copy(@"only https:// URLs are allowed");
            return NULL;
        }

        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        FFCURLDelegate *delegate = [[FFCURLDelegate alloc] initWithMaxBytes:max_bytes semaphore:done];
        NSURLSessionConfiguration *configuration = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        configuration.timeoutIntervalForRequest = 15.0;
        configuration.timeoutIntervalForResource = 20.0;
        configuration.HTTPAdditionalHeaders = @{ @"User-Agent": @"FilideFluctusCursor/1.6" };
        NSURLSession *session = [NSURLSession sessionWithConfiguration:configuration
                                                               delegate:delegate
                                                          delegateQueue:nil];
        NSURLSessionDataTask *task = [session dataTaskWithURL:url];
        [task resume];
        long wait = dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 20LL * NSEC_PER_SEC));
        if (wait != 0) {
            [task cancel];
            delegate.error = [NSError errorWithDomain:@"FilideFluctusCursor.HTTP"
                                                  code:408
                                              userInfo:@{NSLocalizedDescriptionKey: @"HTTPS request timed out"}];
        }
        [session invalidateAndCancel];

        if (delegate.error) {
            if (out_error) *out_error = ffc_error_copy(delegate.error.localizedDescription);
            return NULL;
        }
        if (delegate.data.length > max_bytes) {
            if (out_error) *out_error = ffc_error_copy(@"HTTPS response exceeded size limit");
            return NULL;
        }
        uint8_t *result = malloc(delegate.data.length);
        if (!result && delegate.data.length != 0) {
            if (out_error) *out_error = ffc_error_copy(@"could not allocate HTTPS response");
            return NULL;
        }
        if (delegate.data.length != 0) {
            memcpy(result, delegate.data.bytes, delegate.data.length);
        }
        if (out_len) *out_len = delegate.data.length;
        return result;
    }
}

void ffc_http_free_bytes(uint8_t *bytes) { free(bytes); }
void ffc_http_free_error(char *error) { free(error); }
