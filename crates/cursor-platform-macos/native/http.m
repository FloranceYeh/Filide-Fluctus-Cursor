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

- (void)URLSession:(NSURLSession *)session
              task:(NSURLSessionTask *)task
willPerformHTTPRedirection:(NSHTTPURLResponse *)response
        newRequest:(NSURLRequest *)request
 completionHandler:(void (^)(NSURLRequest * _Nullable))completionHandler {
    NSURL *url = request.URL;
    if (!url || ![url.scheme.lowercaseString isEqualToString:@"https"]) {
        self.error = [NSError errorWithDomain:@"FilideFluctusCursor.HTTP"
                                          code:497
                                      userInfo:@{NSLocalizedDescriptionKey:
                                                     @"HTTPS redirect target is not https://"}];
        completionHandler(nil);
        return;
    }
    completionHandler(request);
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
        NSTimeInterval resourceTimeout = (max_bytes > 4U * 1024U * 1024U) ? 180.0 : 20.0;
        NSURLSessionConfiguration *configuration = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        configuration.timeoutIntervalForRequest = 20.0;
        configuration.timeoutIntervalForResource = resourceTimeout;
        configuration.HTTPAdditionalHeaders = @{ @"User-Agent": @"FilideFluctusCursor/1.6" };
        NSURLSession *session = [NSURLSession sessionWithConfiguration:configuration
                                                               delegate:delegate
                                                          delegateQueue:nil];
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url
                                                                 cachePolicy:NSURLRequestReloadIgnoringLocalCacheData
                                                             timeoutInterval:20.0];
        request.HTTPMethod = @"GET";
        [request setValue:@"FilideFluctusCursor/1.6" forHTTPHeaderField:@"User-Agent"];
        if ([url.host.lowercaseString isEqualToString:@"api.github.com"]) {
            if ([url.path containsString:@"/contents/"]) {
                [request setValue:@"application/vnd.github.raw+json" forHTTPHeaderField:@"Accept"];
            } else {
                [request setValue:@"application/vnd.github+json" forHTTPHeaderField:@"Accept"];
            }
            [request setValue:@"2022-11-28" forHTTPHeaderField:@"X-GitHub-Api-Version"];
        } else {
            [request setValue:@"application/json, application/octet-stream;q=0.9, */*;q=0.1"
             forHTTPHeaderField:@"Accept"];
        }
        NSURLSessionDataTask *task = [session dataTaskWithRequest:request];
        [task resume];
        int64_t waitSeconds = (int64_t)resourceTimeout + 2;
        long wait = dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, waitSeconds * NSEC_PER_SEC));
        BOOL timedOut = (wait != 0);
        if (timedOut) {
            [task cancel];
        }
        [session invalidateAndCancel];
        if (timedOut) {
            // Return immediately without writing delegate.error concurrently with delegate callbacks.
            if (out_error) *out_error = ffc_error_copy(@"HTTPS request timed out (domain=FilideFluctusCursor.HTTP code=408)");
            return NULL;
        }

        if (delegate.error) {
            NSString *message = [NSString stringWithFormat:@"%@ (domain=%@ code=%ld)",
                                 delegate.error.localizedDescription ?: @"HTTPS request failed",
                                 delegate.error.domain ?: @"unknown",
                                 (long)delegate.error.code];
            if (out_error) *out_error = ffc_error_copy(message);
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
