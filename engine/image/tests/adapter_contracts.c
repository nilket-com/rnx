#include "../adapter_provider.h"
#include <assert.h>
#include <limits.h>
#include <string.h>

#define ENTRY(n,id,s,r,a,o) {{(const uint8_t *)(n),sizeof(n)-1},id,s,r,a,o,0}
static const struct rnx_declaration declarations[] = {
	ENTRY("read_csv",1,RNX_CSV,0,0,RNX_FRAME),
	ENTRY("width",2,RNX_INTEGER,RNX_FRAME,0,0),
	ENTRY("to_dense",3,RNX_COLUMNS,RNX_FRAME,0,RNX_DENSE),
	ENTRY("from_dense",4,RNX_CONVERT,0,RNX_DENSE,RNX_TENSOR),
	ENTRY("load",5,RNX_LOAD,0,0,RNX_MLP),
	ENTRY("forward",6,RNX_FORWARD,RNX_MLP,RNX_TENSOR,RNX_TENSOR),
	ENTRY("rank",7,RNX_INTEGER,RNX_TENSOR,0,0),
	ENTRY("elem_count",8,RNX_INTEGER,RNX_TENSOR,0,0),
	ENTRY("shape",9,RNX_PAIR,RNX_DENSE,0,0),
	ENTRY("dtype",10,RNX_TEXT,RNX_DENSE,0,0),
	ENTRY("names",11,RNX_NAMES,RNX_DENSE,0,0),
	ENTRY("dims",12,RNX_TRIPLE,RNX_MLP,0,0),
	ENTRY("display",13,RNX_DISPLAY,RNX_FRAME,0,0),
	ENTRY("display",14,RNX_DISPLAY,RNX_DENSE,0,0),
	ENTRY("display",15,RNX_DISPLAY,RNX_TENSOR,0,0)
};
struct counts { int creates, drops, reads, mode; };
static void put(void *p,uint64_t token) {
	struct counts *c=p;
	assert(token==42 && ++c->drops==1);
}
static void op(void *p,uint32_t id,const struct rnx_adapter_input *input,void *sink,rnx_emit emit) {
	struct counts *c=p;
	struct rnx_adapter_output output={.outcome=RNX_VALUE};
	if (id==5) {
		assert(++c->creates==1 && input->path.len==5 && !memcmp(input->path.data,"model",5));
		output.payload=(struct rnx_created){42,c->mode==1?RNX_TENSOR:RNX_MLP,c->mode==2?SIZE_MAX:c->mode==3?2097152:10,0};
	} else {
		assert(id==12 && input->receiver==42 && c->drops==0);
		++c->reads;
		output.integers[0]=6;
	}
	emit(sink,&output);
}
static void exercise(const char *path, int mode) {
	struct counts counts={.mode=mode};
	struct rnx_adapter_provider provider={&counts,declarations,sizeof(declarations)/sizeof(*declarations),op,put};
	struct rnx_response out={0};
	uint8_t buf[1024]={0};
	struct rnx_adapter_request r={.version=3,.size=sizeof(r),.operation=RNX_OPEN,.output=&out,.buffer=buf,.capacity=sizeof(buf)};
	assert(rnx_engine_adapters_v3(&r)==RNX_INVALID);
	r.provider=&provider;
	--provider.count;
	assert(rnx_engine_adapters_v3(&r)==RNX_REFUSED);
	++provider.count;
#ifdef RNX_IMAGE_CONTROLS
	struct rnx_effects_v1 first={.version=1,.size=sizeof(first),.host_bytes=11};
	struct rnx_effects_v1 second={.version=1,.size=sizeof(second),.host_bytes=19};
	_Alignas(struct rnx_effects_v1) uint32_t short_header[2]={1,sizeof(short_header)};
	assert(rnx_engine_adapters_open_observed_v1(&r,NULL)==RNX_INVALID);
	assert(rnx_engine_adapters_open_observed_v1(&r,(void *)short_header)==RNX_INVALID);
	first.version=2;
	assert(rnx_engine_adapters_open_observed_v1(&r,&first)==RNX_INVALID);
	first.version=1;
	assert(rnx_engine_adapters_open_observed_v1(&r,&first)==RNX_OK);
#else
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
#endif
	r.context=out.handle;
	r.provider=NULL;
	r.operation=RNX_COMPILE;
	r.path=(const uint8_t *)path;
	r.path_len=strlen(path);
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	struct rnx_handle program=out.handle;
	struct rnx_adapter_request other={.version=3,.size=sizeof(r),.operation=RNX_OPEN,.provider=&provider,.output=&out};
#ifdef RNX_IMAGE_CONTROLS
	assert(rnx_engine_adapters_open_observed_v1(&other,&second)==RNX_OK);
#else
	assert(rnx_engine_adapters_v3(&other)==RNX_OK);
#endif
	other.context=out.handle;
	other.operation=RNX_PREPARE;
	other.child=program;
	other.provider=NULL;
	assert(rnx_engine_adapters_v3(&other)==RNX_INVALID);
	other.operation=RNX_CLOSE;
	other.child=(struct rnx_handle){0};
	r.path=NULL;r.path_len=0;r.child=program;r.operation=RNX_PREPARE;r.bytes=1048576;
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.child=out.handle;r.operation=RNX_DRIVE;r.bytes=0;r.fuel=100000;r.capacity=1;
	int status=rnx_engine_adapters_v3(&r);
	assert(status==(mode==0?RNX_OK:RNX_FAILED));
	assert(counts.creates==1 && counts.reads==(mode==0?2:0));
	size_t needed=out.needed;
	if (mode) assert(needed>1 && out.written==1);
	r.operation=RNX_REPORT;r.fuel=0;r.capacity=sizeof(buf);
	assert(rnx_engine_adapters_v3(&r)==status && out.needed==needed && out.written==needed);
	assert(counts.creates==1 && counts.reads==(mode==0?2:0));
	r.operation=RNX_RELEASE_INVOCATION;
	assert(rnx_engine_adapters_v3(&r)==RNX_OK && counts.drops==1);
	r.operation=RNX_CLOSE;r.child=(struct rnx_handle){0};
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	assert(rnx_engine_adapters_v3(&other)==RNX_OK);
#ifdef RNX_IMAGE_CONTROLS
	assert(second.host_bytes==19);
	if (mode==0) assert(first.host_bytes>11);
	assert(rnx_engine_adapters_open_observed_v1(&r,&first)==RNX_INVALID);
#endif
}
/* Use distinct tokens even for the two Dense values. Each allocation must
 * transfer exactly one release obligation, including a result over credit. */
struct export_counts {
	unsigned live, made, dropped, seen_result;
	int oversized, append;
};
static void export_release(void *cookie, uint64_t token) {
	struct export_counts *c=cookie;
	assert(token>=1 && token<=4 && (c->live & (1u<<token)));
	c->live &= ~(1u<<token);
	++c->dropped;
}
static void export_call(void *cookie,uint32_t id,const struct rnx_adapter_input *i,void *sink,rnx_emit emit) {
	struct export_counts *c=cookie;
	struct rnx_adapter_output out={.outcome=RNX_VALUE};
	uint32_t kind=0;
	switch (id) {
	case 1: kind=RNX_FRAME; break;
	case 3: assert(i->receiver==1 && i->dtype==32); kind=RNX_DENSE; break;
	case 4: assert(i->argument==2); kind=RNX_TENSOR; break;
	case 17:
		assert(c->append && i->receiver==1 && i->argument==2 && c->live==6);
		kind=RNX_FRAME;
		break;
	case 2:
		assert(c->append && i->receiver==3 && (c->live & (1u<<3)));
		++c->seen_result;
		out.integers[0]=2;
		break;
	case 16:
		assert(i->receiver==3 && (c->live & (1u<<3)) && !i->argument &&
			!i->selection && !i->dtype && i->count==1 && i->names[0].len==5 &&
			!memcmp(i->names[0].data,"score",5));
		kind=RNX_DENSE;
		break;
	case 7:
		assert(i->receiver==3 && (c->live & (1u<<3)));
		++c->seen_result;
		out.integers[0]=2;
		break;
	case 9:
		assert(i->receiver==4 && (c->live & (1u<<4)));
		out.integers[0]=64; out.integers[1]=1;
		break;
	default: assert(0);
	}
	if (kind) {
		unsigned token=++c->made;
		assert(token<=4);
		c->live |= 1u<<token;
		out.payload=(struct rnx_created){token,kind,token==(c->append ? 3u : 4u) && c->oversized ? 2097152u : 32u,0};
	}
	emit(sink,&out);
}
static void exercise_producer(const char *path, int oversized, int append) {
	struct rnx_declaration rows[sizeof(declarations)/sizeof(*declarations)+1];
	memcpy(rows,declarations,sizeof(declarations));
	size_t last=sizeof(rows)/sizeof(*rows)-1;
	rows[last]=append
		? (struct rnx_declaration)ENTRY("with_dense",17,RNX_NATIVE_PAIR,RNX_FRAME,RNX_DENSE,RNX_FRAME)
		: (struct rnx_declaration)ENTRY("to_dense",16,RNX_NAMED_PRODUCER,RNX_TENSOR,0,RNX_DENSE);
	struct export_counts counts={.oversized=oversized,.append=append};
	struct rnx_adapter_provider provider={&counts,rows,last,export_call,export_release};
	struct rnx_response out={0};
	struct rnx_adapter_request r={.version=3,.size=sizeof(r),.operation=RNX_OPEN,.output=&out,.provider=&provider};
	/* An older provider still opens; its absent export is refused before effects. */
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.context=out.handle; r.operation=RNX_COMPILE; r.provider=NULL;
	r.path=(const uint8_t *)path; r.path_len=strlen(path);
	assert(rnx_engine_adapters_v3(&r)==RNX_REFUSED && counts.made==0);
	r.operation=RNX_CLOSE; r.path=NULL; r.path_len=0;
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.context=(struct rnx_handle){0}; r.operation=RNX_OPEN; r.provider=&provider;
	++provider.count;
	rows[last].result=RNX_TENSOR;
	assert(rnx_engine_adapters_v3(&r)==RNX_REFUSED);
	rows[last].result=append ? RNX_FRAME : RNX_DENSE;
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.context=out.handle; r.operation=RNX_COMPILE; r.provider=NULL;
	r.path=(const uint8_t *)path; r.path_len=strlen(path);
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.child=out.handle; r.operation=RNX_PREPARE; r.path=NULL; r.path_len=0;
	r.bytes=1<<20;
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.child=out.handle; r.bytes=0; r.operation=RNX_DRIVE; r.fuel=10000;
	assert(rnx_engine_adapters_v3(&r)==(oversized ? RNX_FAILED : RNX_OK));
	r.operation=RNX_RELEASE_INVOCATION; r.fuel=0;
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	r.operation=RNX_CLOSE; r.child=(struct rnx_handle){0};
	assert(rnx_engine_adapters_v3(&r)==RNX_OK);
	assert(counts.made==(append ? 3u : 4u) && counts.dropped==counts.made && !counts.live &&
		counts.seen_result==(unsigned)!oversized);
}
/* Only the two new declarations are optional. A factory with no matching
 * builder still opens and refuses the file before its first callback. */
static void options_call(void *cookie, uint32_t id, const struct rnx_adapter_input *i,
                         void *sink, rnx_emit emit) {
    struct export_counts *c=cookie;
    unsigned token=++c->made;
    assert(token<=4 && !i->argument);
    if (id==16) {
        assert(!i->receiver && !i->selection);
    } else {
        assert(id==17 && i->receiver==1 && (c->live & (1u<<1)));
        assert(i->selection==(token==2));
    }
    c->live |= 1u<<token;
    struct rnx_adapter_output out={.outcome=RNX_VALUE,
        .payload={token,RNX_SORT_OPTIONS,token==2 && c->oversized ? 2097152u : 32u,0}};
    emit(sink,&out);
}
static void exercise_options(const char *path,int oversized) {
    const size_t base=sizeof(declarations)/sizeof(*declarations);
    struct rnx_declaration rows[sizeof(declarations)/sizeof(*declarations)+2];
    memcpy(rows,declarations,sizeof(declarations));
    rows[base]=(struct rnx_declaration)ENTRY("new",16,RNX_FILE_FACTORY,0,0,RNX_SORT_OPTIONS);
    rows[base+1]=(struct rnx_declaration)ENTRY("with_order_descending",17,RNX_BOOL_BUILDER,RNX_SORT_OPTIONS,0,RNX_SORT_OPTIONS);
    struct export_counts c={.oversized=oversized};
    struct rnx_adapter_provider provider={&c,rows,base+2,options_call,export_release};
    struct rnx_response out={0};
    struct rnx_adapter_request r={.version=3,.size=sizeof(r),.operation=RNX_OPEN,.output=&out,.provider=&provider};
    rows[base+1].result=RNX_FRAME;
    assert(rnx_engine_adapters_v3(&r)==RNX_REFUSED);
    rows[base+1].result=RNX_SORT_OPTIONS;
    --provider.count;
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    r.context=out.handle; r.operation=RNX_COMPILE; r.provider=NULL;
    r.path=(const uint8_t *)path; r.path_len=strlen(path);
    assert(rnx_engine_adapters_v3(&r)==RNX_REFUSED && c.made==0);
    r.operation=RNX_CLOSE; r.path=NULL; r.path_len=0;
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    ++provider.count;
    r.context=(struct rnx_handle){0}; r.provider=&provider; r.operation=RNX_OPEN;
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    r.context=out.handle; r.operation=RNX_COMPILE; r.provider=NULL;
    r.path=(const uint8_t *)path; r.path_len=strlen(path);
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    r.child=out.handle; r.operation=RNX_PREPARE; r.path=NULL; r.path_len=0; r.bytes=1u<<20;
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    r.child=out.handle; r.bytes=0; r.fuel=10000; r.operation=RNX_DRIVE;
    assert(rnx_engine_adapters_v3(&r)==(oversized ? RNX_FAILED : RNX_OK));
    r.fuel=0; r.operation=RNX_RELEASE_INVOCATION;
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    r.operation=RNX_CLOSE; r.child=(struct rnx_handle){0};
    assert(rnx_engine_adapters_v3(&r)==RNX_OK);
    assert(c.made==(oversized ? 2u : 4u) && c.dropped==c.made && !c.live);
}
int main(int argc,char **argv) {
	assert(argc==6);
	for (int oversized=0;oversized<=1;++oversized) {
		exercise_producer(argv[3],oversized,0);
		exercise_producer(argv[4],oversized,1);
		exercise_options(argv[5],oversized);
	}
	struct counts counts={0};
	struct rnx_adapter_provider provider={&counts,declarations,sizeof(declarations)/sizeof(*declarations),op,put};
	int32_t exit_code=-1;
	struct rnx_stock_request file={.version=4,.size=sizeof(file),.path=argv[2],.fuel=100000,.exit_code=&exit_code};
	assert(rnx_engine_provider_file_v4(&file,NULL)==RNX_INVALID && exit_code==-1);
	assert(rnx_engine_provider_file_v4(&file,&provider)==RNX_OK && exit_code==0);
	assert(!counts.creates && !counts.reads && !counts.drops);
	file.path=argv[1];
	assert(rnx_engine_provider_file_v4(&file,&provider)==RNX_OK && exit_code==0);
	assert(counts.creates==1 && counts.reads==2 && counts.drops==1);
	for (int mode=0;mode<4;++mode) exercise(argv[1],mode);
	return 0;
}
