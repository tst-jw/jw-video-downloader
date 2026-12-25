package org.jwvd.portability.qa;
import android.content.Context;
import android.media.*;
import android.net.Uri;
import java.io.*;
import java.nio.*;
final class WhisperAudio {
    static void decode(Context ctx,Uri uri,File target,CatalogClient.Cancel cancel) throws Exception {
        MediaExtractor extractor=new MediaExtractor();MediaCodec codec=null;
        try{
            extractor.setDataSource(ctx,uri,null);
            MediaFormat input=null;int track=-1;
            for(int i=0;i<extractor.getTrackCount();i++){MediaFormat f=extractor.getTrackFormat(i);String mime=f.getString(MediaFormat.KEY_MIME);if(mime!=null&&mime.startsWith("audio/")){input=f;track=i;break;}}
            if(track<0)throw new IOException("Aucune piste audio");
            if(input.containsKey(MediaFormat.KEY_DURATION)&&input.getLong(MediaFormat.KEY_DURATION)>1800L*1000000)throw new IOException("Limite DEV : 30 minutes");
            extractor.selectTrack(track);codec=MediaCodec.createDecoderByType(input.getString(MediaFormat.KEY_MIME));codec.configure(input,null,null,0);codec.start();
            MediaCodec.BufferInfo info=new MediaCodec.BufferInfo();boolean inDone=false,outDone=false;int sampleRate=input.getInteger(MediaFormat.KEY_SAMPLE_RATE),channels=input.getInteger(MediaFormat.KEY_CHANNEL_COUNT),encoding=AudioFormat.ENCODING_PCM_16BIT;long emitted=0,frames=0;
            try(DataOutputStream out=new DataOutputStream(new BufferedOutputStream(new FileOutputStream(target)))){
                while(!outDone){
                    if(cancel.cancelled()||Thread.currentThread().isInterrupted())throw new InterruptedIOException("Décodage interrompu");
                    if(!inDone){int i=codec.dequeueInputBuffer(10000);if(i>=0){ByteBuffer b=codec.getInputBuffer(i);if(b==null)throw new IOException("Tampon absent");b.clear();int n=extractor.readSampleData(b,0);if(n<0){codec.queueInputBuffer(i,0,0,0,MediaCodec.BUFFER_FLAG_END_OF_STREAM);inDone=true;}else{codec.queueInputBuffer(i,0,n,extractor.getSampleTime(),0);extractor.advance();}}}
                    int i=codec.dequeueOutputBuffer(info,10000);
                    if(i==MediaCodec.INFO_OUTPUT_FORMAT_CHANGED){MediaFormat f=codec.getOutputFormat();sampleRate=f.getInteger(MediaFormat.KEY_SAMPLE_RATE);channels=f.getInteger(MediaFormat.KEY_CHANNEL_COUNT);encoding=f.containsKey(MediaFormat.KEY_PCM_ENCODING)?f.getInteger(MediaFormat.KEY_PCM_ENCODING):AudioFormat.ENCODING_PCM_16BIT;if(frames!=0)throw new IOException("Format audio changeant non pris en charge");}
                    else if(i>=0){
                        ByteBuffer b=codec.getOutputBuffer(i);if(b!=null && info.size>0){
                            if(sampleRate<8000||sampleRate>192000||channels<1||channels>16)throw new IOException("Format audio non pris en charge");
                            int bytes=encoding==AudioFormat.ENCODING_PCM_FLOAT?4:encoding==AudioFormat.ENCODING_PCM_16BIT?2:0;if(bytes==0)throw new IOException("PCM non pris en charge");
                            b.order(ByteOrder.LITTLE_ENDIAN);b.position(info.offset);b.limit(info.offset+info.size);
                            while(b.remaining()>=channels*bytes){
                                float sum=0;for(int c=0;c<channels;c++)sum+=bytes==4?b.getFloat():b.getShort()/32768f;
                                frames++;long wanted=frames*16000/sampleRate;
                                while(emitted<wanted){if(emitted>=16000L*1800)throw new IOException("Limite DEV : 30 minutes");float v=Math.max(-1f,Math.min(1f,sum/channels));out.writeInt(Integer.reverseBytes(Float.floatToIntBits(v)));emitted++;}
                            }
                        }
                        codec.releaseOutputBuffer(i,false);outDone=(info.flags&MediaCodec.BUFFER_FLAG_END_OF_STREAM)!=0;
                    }
                }
            }
            if(emitted==0)throw new IOException("Aucun échantillon audio décodé");
        }finally{if(codec!=null){try{codec.stop();}catch(Exception ignored){}codec.release();}extractor.release();}
    }
}
