// Synthetic macOS CLI. A native executable exercises the same sandbox as Claude.
#include <stdio.h>
#include <time.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "--version")) {
        puts("2.1.358 (Claude Code)");
        return 0;
    }
    if (argc == 4 && !strcmp(argv[1],"auth")) {
        puts("{\"loggedIn\":true,\"authMethod\":\"oauth_token\",\"apiProvider\":\"firstParty\"}");
        return 0;
    }
    const char *args[] = {"--safe-mode", "-p", "--input-format", "stream-json",
        "--output-format", "stream-json", "--verbose", "--no-session-persistence",
        "--strict-mcp-config", "--tools", "", "--setting-sources", "user"};
    if (argc != 14) return 2;
    for (int i = 1; i < argc; ++i)
        if (strcmp(argv[i], args[i-1])) return 3;
    char line[512];
    if (!fgets(line, sizeof(line), stdin) ||
        strcmp(line, "{\"type\":\"control_request\",\"request_id\":\"pb\",\"request\":{\"subtype\":\"get_usage\",\"skip_behaviors\":true}}\n"))
        return 4;
    // A helper must not be able to start, even if settings ask for one.
    if (fork() != -1) return 5;
    const char *mode = getenv("PB_FIXTURE");
    if (mode && !strcmp(mode, "hang")) {
        FILE *pid = fopen(getenv("PB_COUNTER"),"w");
        if (!pid) return 8;
        fprintf(pid,"%d",getpid());
        fclose(pid);
        sleep(35);
        return 6;
    }
    const char *dir = getenv("CLAUDE_CONFIG_DIR");
    if (dir && strstr(dir, "/profile")) {
        const char *flag = getenv("PB_SCENARIO");
        if (flag) {
            FILE *scenario = fopen(flag, "r");
            int choice = scenario ? fgetc(scenario) : 0;
            if (scenario) fclose(scenario);
            if (choice == 'H') {
                FILE *pid = fopen(flag,"w");
                if (!pid) return 8;
                fprintf(pid,"%d",getpid());
                fclose(pid);
                sleep(35);
                return 6;
            }
            if (choice == 'E') {
                puts("{\"type\":\"control_response\",\"response\":{\"request_id\":\"pb\",\"subtype\":\"success\",\"response\":{\"rate_limits_available\":false,\"rate_limits\":null}}}");
                return 0;
            }
        }
        FILE *f = fopen(getenv("PB_COUNTER"), "a");
        if (!f) return 7;
        fputs("usage\n",f);
        fclose(f);
        time_t base = strtoll(getenv("PB_EPOCH"), NULL, 10);
        time_t short_reset = base + 8100, long_reset = base + 363600;
        char a[32], b[32];
        strftime(a,sizeof(a),"%Y-%m-%dT%H:%M:%SZ",gmtime(&short_reset));
        strftime(b,sizeof(b),"%Y-%m-%dT%H:%M:%S+00:00",gmtime(&long_reset));
        printf("{\"type\":\"control_response\",\"response\":{\"request_id\":\"pb\",\"subtype\":\"success\",\"response\":{\"subscription_type\":\"max\",\"rate_limits_available\":true,\"rate_limits\":{\"five_hour\":{\"utilization\":88,\"resets_at\":\"%s\"},\"seven_day\":{\"utilization\":22,\"resets_at\":\"%s\"}}}}}\n",a,b);
    } else if (mode && !strcmp(mode,"null")) {
        puts("{\"type\":\"control_response\",\"response\":{\"request_id\":\"pb\",\"subtype\":\"success\",\"response\":{\"rate_limits_available\":true,\"rate_limits\":null}}}");
    } else {
        puts("{\"type\":\"control_response\",\"response\":{\"request_id\":\"pb\",\"subtype\":\"success\",\"response\":{\"rate_limits_available\":false,\"rate_limits\":null}}}");
    }
    return 0;
}
