// The functions of engine/src/phone.rs. Give every answer back to newsmetric_free.
#pragma clang assume_nonnull begin
char *newsmetric_refresh(const char *database);
char *newsmetric_request(const char *database, const char *path, const char *body);
void newsmetric_free(char *text);
#pragma clang assume_nonnull end
